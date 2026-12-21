use ashpd::desktop::{remote_desktop::RemoteDesktop, screencast::Screencast};
use atspi_proxies::{accessible::AccessibleProxy, bus::BusProxy};
use octo_core::session::*;
use octo_linux::{
    Desktop, Grant,
    native::{AtSpi, close_portal, subscribe},
};
use std::{
    env,
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use zbus::{Connection, fdo::DBusProxy, proxy::CacheProperties};

struct ChildApp(Child, mpsc::Receiver<String>);

impl Drop for ChildApp {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl ChildApp {
    fn start(desktop: Desktop) -> Self {
        let mut child = Command::new("/usr/bin/python3")
            .args(["-I", "-c", include_str!("fixture.py")])
            .env("GTK_MODULES", "atk-bridge")
            .env("NO_AT_BRIDGE", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let app = Self(child, rx);
        let display = app.line();
        println!("GTK {display}");
        assert_eq!(
            display,
            if desktop == Desktop::X11 {
                "X11Display"
            } else {
                "GdkWaylandDisplay"
            }
        );
        app
    }
    fn line(&self) -> String {
        self.1
            .recv_timeout(Duration::from_secs(6))
            .expect("GTK fixture deadline")
    }
    fn expect(&mut self, command: &str, expected: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{command}").unwrap();
        assert_eq!(self.line(), expected);
    }
}

type Proxy = AccessibleProxy<'static>;
async fn proxy(bus: &Connection, owner: &str, path: &str) -> Proxy {
    AccessibleProxy::builder(bus)
        .destination(owner.to_owned())
        .unwrap()
        .path(path.to_owned())
        .unwrap()
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .unwrap()
}

struct Pair {
    target: Target,
    window: Proxy,
    value: Proxy,
}
async fn discover(pid: u32) -> (Pair, Pair) {
    let session = Connection::session().await.unwrap();
    let address = BusProxy::new(&session)
        .await
        .unwrap()
        .get_address()
        .await
        .unwrap();
    let bus = zbus::connection::Builder::address(address.as_str())
        .unwrap()
        .build()
        .await
        .unwrap();
    let dbus = DBusProxy::new(&bus).await.unwrap();
    let mut owners = vec![];
    for name in dbus.list_names().await.unwrap() {
        if name.as_str().starts_with(':')
            && dbus.get_connection_unix_process_id((&name).into()).await == Ok(pid)
        {
            owners.push(name.as_str().to_owned());
        }
    }
    let [app]: [String; 1] = owners.try_into().expect("one fixture bus owner");
    let root = proxy(&bus, &app, "/org/a11y/atspi/accessible/root").await;
    let mut pairs = std::collections::HashMap::new();
    for reference in root.get_children().await.unwrap() {
        assert_eq!(reference.name_as_str(), Some(app.as_str()));
        let path = reference.path_as_str();
        let window = proxy(&bus, &app, path).await;
        let name = window.name().await.unwrap();
        let [child] = window
            .get_children()
            .await
            .unwrap()
            .try_into()
            .expect("direct text child");
        assert_eq!(child.name_as_str(), Some(app.as_str()));
        let value = proxy(&bus, &app, child.path_as_str()).await;
        assert_eq!(value.name().await.unwrap(), "Notifications");
        let target = Target {
            app: app.clone(),
            window: path.into(),
        };
        assert!(
            pairs
                .insert(
                    name,
                    Pair {
                        target,
                        window,
                        value
                    }
                )
                .is_none()
        );
    }
    assert_eq!(pairs.len(), 2);
    (
        pairs.remove("Octo Guest Settings").unwrap(),
        pairs.remove("Octo Guest Other").unwrap(),
    )
}

fn policy() -> Policy {
    Policy {
        enabled: true,
        observe: Decision::Allow,
        input: Decision::Allow,
        ttl: Duration::from_secs(20),
        ..Default::default()
    }
}

struct Live {
    session: octo_linux::Session<AtSpi>,
    read: Request,
    action: Request,
    snapshot: String,
}
impl Live {
    fn revoked(&mut self, grant: &Grant, target: &Target) {
        assert_eq!(
            grant.can_capture(&policy(), target),
            Err(Status::PermissionRequired)
        );
        let result = self.session.execute(self.action.clone());
        assert_eq!(result.status, Status::PermissionRequired);
        assert_eq!(result.outcome, Some(Outcome::NotApplied));
        assert_eq!(
            self.session.execute(self.read.clone()).status,
            Status::PermissionRequired
        );
    }
}

fn exercise(app: &mut ChildApp, pair: &Pair, other: &Pair, grant: &Grant, updated: bool) -> Live {
    let mut denied = policy();
    denied.observe = Decision::Deny;
    let bind = |value: &Proxy, p| AtSpi::bind(grant.clone(), pair.window.clone(), value.clone(), p);
    assert!(matches!(bind(&pair.value, denied), Err(Status::Denied)));
    assert!(matches!(
        bind(&other.value, policy()),
        Err(Status::TargetChanged)
    ));
    let open = Request::Open {
        target: pair.target.clone(),
    };
    let mut session = bind(&pair.value, policy()).unwrap();
    assert_eq!(
        session
            .execute(Request::Open {
                target: other.target.clone()
            })
            .status,
        Status::TargetChanged
    );
    let id = session.execute(open).session_id.unwrap();
    let read = Request::Observe {
        session_id: id.clone(),
    };
    let first = session.execute(read.clone());
    assert_eq!(first.status, Status::Ok);
    let first = first.observation.unwrap();
    assert_eq!(first.checked, updated);
    if !updated {
        app.expect("update", "off on");
    }
    let fresh = session.execute(read.clone()).observation.unwrap();
    assert!(fresh.checked);
    assert_ne!(fresh.snapshot_id, first.snapshot_id);
    let act = |o: &Observation, key: &str| Request::Act {
        session_id: id.clone(),
        request_id: key.into(),
        snapshot_id: o.snapshot_id.clone(),
        element_id: o.element_id.clone(),
    };
    assert_eq!(
        session.execute(act(&first, "old")).status,
        Status::StaleSnapshot
    );
    let last = session.execute(read.clone()).observation.unwrap();
    let refusal = session.execute(act(&last, "unsupported"));
    assert_eq!(refusal.status, Status::Unsupported);
    assert_eq!(refusal.outcome, Some(Outcome::NotApplied));
    app.expect("state", "off on");
    println!(
        "readiness {}",
        serde_json::to_string(&grant.readiness(&policy(), true, false)).unwrap()
    );
    let snapshot = session.execute(read.clone()).observation.unwrap();
    Live {
        session,
        read,
        action: act(&snapshot, "after-close"),
        snapshot: snapshot.snapshot_id,
    }
}

async fn test(desktop: Desktop) {
    let mut app = ChildApp::start(desktop);
    app.expect("state", "off off");
    let (pair, other) = discover(app.0.id()).await;
    let bus = Connection::session().await.unwrap();
    let dbus = DBusProxy::new(&bus).await.unwrap();
    let owner = match desktop {
        Desktop::GnomeWayland => Some("org.gnome.Shell"),
        Desktop::KdeWayland => Some("org.kde.KWin"),
        Desktop::X11 => None,
        Desktop::Unsupported => unreachable!(),
    };
    if let Some(owner) = owner {
        assert!(
            dbus.name_has_owner(owner.try_into().unwrap())
                .await
                .unwrap()
        );
    }
    let interfaces = zbus::fdo::IntrospectableProxy::builder(&bus)
        .destination("org.freedesktop.portal.Desktop")
        .unwrap()
        .path("/org/freedesktop/portal/desktop")
        .unwrap()
        .build()
        .await
        .unwrap()
        .introspect()
        .await
        .unwrap();
    let offered = |name: &str| {
        interfaces.contains(&format!("interface name=\"org.freedesktop.portal.{name}\""))
    };
    let sc = Screencast::new().await;
    match RemoteDesktop::new().await {
        Ok(rd) => println!(
            "RemoteDesktop {:?}",
            rd.available_device_types().await.unwrap()
        ),
        Err(_) if desktop == Desktop::X11 && !offered("RemoteDesktop") => {
            println!("RemoteDesktop unsupported")
        }
        Err(e) => panic!("RemoteDesktop discovery: {e}"),
    }
    if desktop == Desktop::X11 {
        assert!(
            sc.is_err() && !offered("ScreenCast"),
            "the isolated X11 profile should have no ScreenCast portal"
        );
        println!("ScreenCast unsupported");
    }
    let mut previous = String::new();
    for updated in [false, true] {
        // The host allows only AT-SPI on this fixture. Creating an unstarted
        // portal session is lifecycle evidence, never permission to capture.
        let grant = Grant::approved(pair.target.clone(), desktop, Decision::Deny).unwrap();
        let portal = if desktop != Desktop::X11 {
            let sc = sc.as_ref().unwrap();
            println!(
                "ScreenCast {:?}",
                sc.available_source_types().await.unwrap()
            );
            assert_eq!(grant.check(&pair.target), Err(Status::PermissionRequired));
            Some(sc.create_session(Default::default()).await.unwrap())
        } else {
            None
        };
        let watcher = if let Some(p) = &portal {
            Some(subscribe(p, grant.clone()).await.unwrap())
        } else {
            None
        };
        thread::scope(|scope| {
            let abort = watcher.map(|future| {
                let (task, handle) = futures_util::future::abortable(future);
                scope.spawn(move || {
                    async_io::block_on(futures_lite::future::or(
                        async {
                            let _ = task.await;
                        },
                        async {
                            async_io::Timer::after(Duration::from_secs(8)).await;
                        },
                    ))
                });
                handle
            });
            let mut live = exercise(&mut app, &pair, &other, &grant, updated);
            assert_ne!(live.snapshot, previous);
            previous = live.snapshot.clone();
            if updated {
                let Request::Observe { session_id } = live.read.clone() else {
                    unreachable!()
                };
                assert_eq!(
                    live.session.execute(Request::Close { session_id }).status,
                    Status::Ok
                );
            }
            if let Some(p) = &portal {
                let close = close_portal(p, &grant);
                live.revoked(&grant, &pair.target);
                async_io::block_on(futures_lite::future::or(close, async {
                    async_io::Timer::after(Duration::from_secs(3)).await;
                    Err(Status::TimedOut)
                }))
                .unwrap();
            } else {
                grant.close();
            }
            live.revoked(&grant, &pair.target);
            if let Some(handle) = abort {
                handle.abort();
            }
        });
    }
    println!("PASS {desktop:?} fresh text, off-target, unsupported, revoke, reauthorize");
}

pub fn run(mode: Option<&str>) {
    assert!(
        Command::new("/usr/bin/systemd-detect-virt")
            .arg("--vm")
            .output()
            .unwrap()
            .status
            .success()
    );
    let desktop = Desktop::detect(
        &env::var("XDG_SESSION_TYPE").unwrap(),
        &env::var("XDG_CURRENT_DESKTOP").unwrap(),
    );
    assert_ne!(desktop, Desktop::Unsupported);
    use super::stream::{self, Mode};
    match mode {
        Some("--stream") => return stream::run(desktop, Mode::Local),
        Some("--stream-timeout") => return stream::run(desktop, Mode::Timeout),
        Some("--stream-revoke") => return stream::run(desktop, Mode::Revoke),
        Some(_) => panic!("unsupported guest mode"),
        None => {}
    }
    async_io::block_on(futures_lite::future::or(test(desktop), async {
        async_io::Timer::after(Duration::from_secs(25)).await;
        panic!("guest deadline")
    }));
}
