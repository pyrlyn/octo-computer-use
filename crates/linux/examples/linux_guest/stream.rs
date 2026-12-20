//! Opt-in, manually authorized ScreenCast check on the isolated guest only.
use ashpd::desktop::{
    PersistMode,
    screencast::{Screencast, SelectSourcesOptions, SourceType},
};
use octo_core::session::*;
use octo_linux::{
    Desktop, Grant,
    native::{close_portal, subscribe},
};
use std::{
    io::{BufRead, BufReader},
    os::fd::OwnedFd,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

type Properties = std::collections::HashMap<String, zbus::zvariant::OwnedValue>;

fn unlocked(properties: &Properties) -> Result<(), Status> {
    let flag = |key: &str| {
        properties
            .get(key)
            .and_then(|value| bool::try_from(value).ok())
    };
    if flag("Active") == Some(true) && flag("LockedHint") == Some(false) {
        Ok(())
    } else {
        Err(Status::PermissionRequired)
    }
}

async fn check_seat(seat: &zbus::Proxy<'_>) -> Result<(), Status> {
    // The self alias resolves to this process's logind session. Read both
    // properties in one uncached call, including after the human chooses.
    let properties: Properties = futures_lite::future::or(
        async {
            seat.call("GetAll", &("org.freedesktop.login1.Session",))
                .await
                .map_err(|_| Status::PermissionRequired)
        },
        async {
            async_io::Timer::after(Duration::from_secs(1)).await;
            Err(Status::TimedOut)
        },
    )
    .await?;
    unlocked(&properties)
}

async fn guard_guest(desktop: Desktop, test_timeout: bool) -> Result<(), Status> {
    let system = zbus::Connection::system()
        .await
        .map_err(|_| Status::PermissionRequired)?;
    let seat = zbus::Proxy::new(
        &system,
        "org.freedesktop.login1",
        "/org/freedesktop/login1/session/self",
        "org.freedesktop.DBus.Properties",
    )
    .await
    .map_err(|_| Status::PermissionRequired)?;
    check_seat(&seat).await?;
    futures_lite::future::or(
        async {
            loop {
                async_io::Timer::after(Duration::from_millis(250)).await;
                check_seat(&seat).await?;
            }
        },
        check(desktop, test_timeout, &seat),
    )
    .await
}

struct Task(Child, mpsc::Receiver<String>);

impl Task {
    fn start(program: &str, source: Option<(OwnedFd, u32)>) -> Self {
        let mut cmd = Command::new("/usr/bin/python3");
        cmd.args(["-I", "-c", program]);
        if let Some((socket, node)) = source {
            cmd.env("PIPEWIRE_REMOTE", "octo-no-default")
                .stdin(Stdio::from(socket))
                .arg(node.to_string());
        } else {
            cmd.stdin(Stdio::null());
        }
        let mut process = cmd.stdout(Stdio::piped()).spawn().unwrap();
        let reader = BufReader::new(process.stdout.take().unwrap());
        let (tx, rx) = mpsc::sync_channel(2);
        thread::spawn(move || {
            for line in reader.lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self(process, rx)
    }

    async fn line(&self) -> Result<String, Status> {
        loop {
            match self.1.try_recv() {
                Ok(line) => return Ok(line),
                Err(mpsc::TryRecvError::Empty) => {
                    async_io::Timer::after(Duration::from_millis(20)).await;
                }
                Err(_) => return Err(Status::Unverified),
            }
        }
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

type Portal = ashpd::desktop::Session<Screencast>;

async fn choose(cast: &Screencast, portal: &Portal, seconds: u64) -> Result<u32, Status> {
    let options = SelectSourcesOptions::default()
        .set_sources(SourceType::WINDOW)
        .set_multiple(false)
        .set_persist_mode(PersistMode::DoNot);
    cast.select_sources(portal, options)
        .await
        .map_err(|_| Status::Unsupported)?
        .response()
        .map_err(|_| Status::Denied)?;
    println!("Waiting for manual portal selection of Octo Live Test");
    let request = futures_lite::future::or(
        async {
            cast.start(portal, None, Default::default())
                .await
                .map_err(|_| Status::Unverified)
        },
        async {
            async_io::Timer::after(Duration::from_secs(seconds)).await;
            Err(Status::TimedOut)
        },
    )
    .await?;
    println!("Received portal Start response");
    let result = request.response().map_err(|_| Status::Denied)?;
    window_node(
        result
            .streams()
            .iter()
            .map(|s| (s.source_type(), s.pipe_wire_node_id())),
        result.restore_token().is_some(),
    )
}

fn window_node(
    mut streams: impl Iterator<Item = (Option<SourceType>, u32)>,
    persistent: bool,
) -> Result<u32, Status> {
    // In PipeWire the all-ones identifier can request any node. Fail closed.
    match (streams.next(), streams.next()) {
        (Some((Some(kind), id)), None)
            if kind == SourceType::WINDOW && !persistent && id != 0 && id != u32::MAX =>
        {
            Ok(id)
        }
        _ => Err(Status::TargetChanged),
    }
}

async fn consume(
    desktop: Desktop,
    cast: &Screencast,
    portal: &Portal,
    node: u32,
    app: &mut Task,
    seat: &zbus::Proxy<'_>,
) -> Result<(), Status> {
    let target = Target {
        app: format!("octo.pattern.{}", app.0.id()),
        window: "Octo Live Test".into(),
    };
    let policy = Policy {
        enabled: true,
        observe: Decision::Allow,
        input: Decision::Deny,
        ..Default::default()
    };
    // No capture grant exists until a non-persistent, window-only Start succeeds.
    let grant = Grant::approved(target.clone(), desktop, Decision::Allow)?;
    let watch = subscribe(portal, grant.clone()).await?;
    let live = async {
        check_seat(seat).await?;
        grant.can_capture(&policy, &target)?;
        let socket = cast
            .open_pipe_wire_remote(portal, Default::default())
            .await
            .map_err(|_| Status::PermissionRequired)?;
        if !matches!(app.0.try_wait(), Ok(None)) {
            return Err(Status::TargetChanged);
        }
        check_seat(seat).await?;
        grant.can_capture(&policy, &target)?;
        println!("{desktop:?} opened portal PipeWire remote for one ephemeral window");
        let consumer = Task::start(include_str!("consumer.py"), Some((socket, node)));
        let line = consumer.line().await?;
        let fields: Vec<_> = line.split_whitespace().collect();
        if !matches!(fields.as_slice(), ["verified", frames, "3"] if frames.parse::<u32>().is_ok_and(|n|n>=4))
        {
            return Err(Status::Unverified);
        }
        if !matches!(app.0.try_wait(), Ok(None)) {
            return Err(Status::TargetChanged);
        }
        check_seat(seat).await?;
        grant.can_capture(&policy, &target)?;
        println!("{desktop:?} {line}");
        Ok(consumer)
    };
    // Keep the watcher alive through local revocation. Dropping it also revokes.
    futures_lite::pin!(watch);
    let mut consumer = futures_lite::future::or(
        async {
            (&mut watch).await;
            Err(Status::PermissionRequired)
        },
        live,
    )
    .await?;
    let close = close_portal(portal, &grant);
    assert_eq!(
        grant.can_capture(&policy, &target),
        Err(Status::PermissionRequired)
    );
    close.await?;
    if consumer.line().await? != "ended" {
        return Err(Status::Unverified);
    }
    while consumer
        .0
        .try_wait()
        .map_err(|_| Status::Unverified)?
        .is_none()
    {
        async_io::Timer::after(Duration::from_millis(20)).await;
    }
    if !consumer.0.wait().is_ok_and(|status| status.success()) {
        return Err(Status::Unverified);
    }
    println!("PASS {desktop:?} live window frames, revocation and PipeWire shutdown");
    Ok(())
}

async fn check(desktop: Desktop, test_timeout: bool, seat: &zbus::Proxy<'_>) -> Result<(), Status> {
    if !matches!(desktop, Desktop::GnomeWayland | Desktop::KdeWayland) {
        return Err(Status::Unsupported);
    }
    let mut app = Task::start(include_str!("pattern.py"), None);
    match app.line().await?.as_str() {
        "wayland" => println!("{desktop:?} synthetic window repainted via Wayland"),
        "stalled" => {
            eprintln!("No changing Wayland paints before the fixture deadline");
            return Err(Status::TimedOut);
        }
        "wrong size" => return Err(Status::TargetChanged),
        _ => return Err(Status::Unsupported),
    }
    let cast = Screencast::new().await.map_err(|_| Status::Unsupported)?;
    let portal = cast
        .create_session(Default::default())
        .await
        .map_err(|_| Status::PermissionRequired)?;
    let choice = choose(&cast, &portal, if test_timeout { 3 } else { 540 }).await;
    if let Ok(node) = choice
        && !test_timeout
    {
        return consume(desktop, &cast, &portal, node, &mut app, seat).await;
    }
    // Request cancellation is expected. Never open the remote on this branch.
    let closed = portal.close().await;
    if test_timeout && choice == Err(Status::TimedOut) && closed.is_ok() {
        println!("PASS {desktop:?} Start timeout, closed without grant or PipeWire access");
        return Ok(());
    }
    Err(choice.err().unwrap_or(Status::Unverified))
}

pub fn run(desktop: Desktop, test_timeout: bool) {
    let result = async_io::block_on(futures_lite::future::or(
        guard_guest(desktop, test_timeout),
        async {
            async_io::Timer::after(Duration::from_secs(if test_timeout { 25 } else { 580 })).await;
            Err(Status::TimedOut)
        },
    ));
    if let Err(reason) = result {
        eprintln!("INCOMPLETE {desktop:?} ScreenCast {reason:?}");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_inactive_or_incomplete_seat_blocks_access() {
        let denied = Err(Status::PermissionRequired);
        let mut props = Properties::new();
        assert_eq!(unlocked(&props), denied);
        props.insert("Active".into(), true.into());
        assert_eq!(unlocked(&props), denied);
        props.insert("LockedHint".into(), false.into());
        assert_eq!(unlocked(&props), Ok(()));
        props.insert("LockedHint".into(), true.into());
        assert_eq!(unlocked(&props), denied);
        props.insert("LockedHint".into(), false.into());
        props.insert("Active".into(), false.into());
        assert_eq!(unlocked(&props), denied);
        props.insert("Active".into(), 1u32.into());
        assert_eq!(unlocked(&props), denied);
    }

    #[test]
    fn one_ephemeral_window_only() {
        let valid = (Some(SourceType::WINDOW), 42);
        let err = Err(Status::TargetChanged);
        assert_eq!(window_node([valid].into_iter(), false), Ok(42));
        assert_eq!(window_node([valid].into_iter(), true), err);
        assert_eq!(window_node([valid, valid].into_iter(), false), err);
        assert_eq!(window_node(std::iter::empty(), false), err);
        for invalid in [
            (None, 42),
            (Some(SourceType::MONITOR), 42),
            (Some(SourceType::MONITOR | SourceType::WINDOW), 42),
            (Some(SourceType::WINDOW), 0),
            (Some(SourceType::WINDOW), u32::MAX),
        ] {
            assert_eq!(window_node([invalid].into_iter(), false), err);
        }
    }
}
