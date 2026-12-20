use core_foundation::{
    base::{CFType, TCFType},
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::CFString,
};
use octo_core::session::*;
use octo_macos::ax::Guest;
use std::{
    cell::{Cell, RefCell},
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> CFDictionaryRef;
}

fn console() -> bool {
    // SAFETY: Copy returns an owned dictionary or null outside a GUI session.
    let session: CFDictionary<CFString, CFType> = unsafe {
        let dict = CGSessionCopyCurrentDictionary();
        if dict.is_null() {
            return false;
        }
        CFDictionary::wrap_under_create_rule(dict)
    };
    let flag = |key: &str| {
        session
            .find(CFString::new(key))
            .and_then(|v| v.downcast::<CFBoolean>())
            .map(bool::from)
    };
    flag("kCGSSessionOnConsoleKey") == Some(true)
        && flag("kCGSessionLoginDoneKey") == Some(true)
        && !session.contains_key(&CFString::new("CGSSessionScreenIsLocked"))
}

fn policy(input: Decision) -> Policy {
    Policy {
        enabled: true,
        observe: Decision::Allow,
        input,
        ttl: Duration::from_secs(30),
        ..Default::default()
    }
}

#[derive(PartialEq, Eq)]
struct Report {
    actions_and_values: [u32; 4],
    focused: bool,
    settings: u32,
    other: u32,
    points: [u32; 2],
    scale: u8,
    generation: u64,
}

struct Fixture {
    child: Rc<RefCell<Child>>,
    replies: Receiver<String>,
    authorized: Rc<Cell<bool>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let mut child = self.child.borrow_mut();
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Fixture {
    fn start() -> Self {
        let model = Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.model"])
            .output()
            .unwrap();
        assert!(
            model.status.success() && model.stdout.starts_with(b"VirtualMac"),
            "guest required"
        );
        assert!(console(), "unlocked console required");
        let path = std::env::current_exe()
            .unwrap()
            .with_file_name("octo-fixture");
        let mut child = Command::new(path)
            .arg("--foreground")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, replies) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let fixture = Self {
            child: Rc::new(RefCell::new(child)),
            replies,
            authorized: Rc::new(Cell::new(true)),
        };
        let until = Instant::now() + Duration::from_secs(5);
        while !fixture.report().focused {
            assert!(Instant::now() < until, "Settings not foreground");
            thread::sleep(Duration::from_millis(50));
        }
        fixture.verify(0);
        fixture
    }

    fn send(&self, command: &str) {
        writeln!(self.child.borrow_mut().stdin.as_mut().unwrap(), "{command}").unwrap();
    }
    fn line(&self) -> String {
        self.replies
            .recv_timeout(Duration::from_secs(5))
            .expect("fixture deadline")
    }
    fn report(&self) -> Report {
        self.send("report");
        let fields: Vec<u32> = self
            .line()
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        let [
            a,
            b,
            c,
            d,
            key,
            settings,
            other,
            width,
            height,
            scale,
            generation,
        ]: [u32; 11] = fields.try_into().expect("fixture report");
        Report {
            actions_and_values: [a, b, c, d],
            focused: key == 1,
            settings,
            other,
            points: [width, height],
            scale: scale.try_into().unwrap(),
            generation: generation.into(),
        }
    }
    fn verify(&self, count: u32) {
        assert_eq!(self.report().actions_and_values, [count, 0, count, 0]);
    }
    fn session(&self, input: Decision) -> Result<(Engine<Guest>, Target), Status> {
        let child = self.child.clone();
        let pid = child.borrow().id() as i32;
        let authorized = self.authorized.clone();
        Guest::session(pid, policy(input), move || {
            authorized.get() && console() && matches!(child.borrow_mut().try_wait(), Ok(None))
        })
    }
}

struct Run {
    engine: Engine<Guest>,
    session_id: String,
}

impl Run {
    fn open(fixture: &Fixture, input: Decision) -> Self {
        let (mut engine, target) = fixture.session(input).unwrap();
        let other = Target {
            window: "octo.Other".into(),
            ..target.clone()
        };
        assert_eq!(
            engine.execute(Request::Open { target: other }).status,
            Status::TargetChanged
        );
        let session_id = engine.execute(Request::Open { target }).session_id.unwrap();
        Self { engine, session_id }
    }
    fn read(&mut self) -> Observation {
        let reply = self.engine.execute(Request::Observe {
            session_id: self.session_id.clone(),
        });
        assert_eq!(reply.status, Status::Ok);
        reply.observation.unwrap()
    }
    fn action(&mut self, id: &str) -> Request {
        let before = self.read();
        assert!(!before.checked);
        Request::Act {
            session_id: self.session_id.clone(),
            request_id: id.into(),
            snapshot_id: before.snapshot_id,
            element_id: before.element_id,
        }
    }
    fn reject(&mut self, action: Request, status: Status) {
        let reply = self.engine.execute(action);
        assert_eq!(reply.status, status);
        assert_eq!(reply.outcome, Some(Outcome::NotApplied));
    }
}

pub fn denial() {
    let fixture = Fixture::start();
    assert!(matches!(
        fixture.session(Decision::Deny),
        Err(Status::PermissionRequired)
    ));
    fixture.verify(0);
    println!("PASS OS AX permission required, zero dispatch");
}

fn refusal(command: &str, expected: Status) {
    let fixture = Fixture::start();
    let mut run = Run::open(&fixture, Decision::Allow);
    let action = run.action(command);
    match command {
        "revoke" => run.engine.revoke(),
        "withdraw" => fixture.authorized.set(false),
        "supersede" => {
            run.read();
        }
        "stall" => {
            fixture.send(command);
            assert_eq!(fixture.line(), "stalling");
        }
        _ => {
            fixture.send(command);
            fixture.verify(0);
        }
    }
    let start = Instant::now();
    run.reject(action, expected);
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(2));
    fixture.verify(0);
    run.engine.revoke();
    println!("PASS {command} {expected:?} {elapsed:?}, zero dispatch");
}

pub fn acceptance() {
    for (command, expected) in [
        ("supersede", Status::StaleSnapshot),
        ("resize", Status::StaleSnapshot),
        ("move", Status::StaleSnapshot),
        ("ambiguous", Status::TargetChanged),
        ("disabled", Status::Denied),
        ("withdraw", Status::Denied),
        ("other", Status::FocusLost),
        ("replace", Status::TargetChanged),
        ("revoke", Status::Denied),
        ("stall", Status::TimedOut),
    ] {
        refusal(command, expected);
    }
    let fixture = Fixture::start();
    let mut run = Run::open(&fixture, Decision::Allow);
    let action = run.action("once");
    let receipt = run.engine.execute(action.clone());
    assert_eq!(receipt.status, Status::Ok);
    assert_eq!(receipt.outcome, Some(Outcome::Applied));
    assert_eq!(run.engine.execute(action), receipt);
    let fresh = run.read();
    assert!(fresh.checked);
    assert_ne!(receipt.observation.unwrap().snapshot_id, fresh.snapshot_id);
    fixture.verify(1);
    assert_eq!(
        run.engine
            .execute(Request::Close {
                session_id: run.session_id
            })
            .status,
        Status::Ok
    );
    println!("PASS Settings off -> on, fresh AX true, Settings actions 1, Other actions 0");
}

#[cfg(feature = "guest-capture")]
pub mod screen;
