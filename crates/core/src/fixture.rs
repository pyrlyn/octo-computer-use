//! Fresh in-memory lab per process. No OS calls or user content.
use crate::session::*;
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

pub fn target() -> Target {
    Target {
        app: "octo.fixture".into(),
        window: "settings".into(),
    }
}

#[derive(Clone, Copy, Default)]
pub enum Fault {
    #[default]
    None,
    Permission,
    Reject,
    TimeoutAfterToggle,
    NoChange,
    LostReadback,
}

pub struct Lab {
    pub state: Reading,
    pub reads: u32,
    pub attempts: u32,
    pub inputs: u32,
    pub fault: Fault,
}

impl Default for Lab {
    fn default() -> Self {
        Self {
            state: Reading {
                target: target(),
                revision: 1,
                element_id: "notifications".into(),
                checked: false,
                focused: true,
            },
            reads: 0,
            attempts: 0,
            inputs: 0,
            fault: Fault::None,
        }
    }
}

#[derive(Clone, Default)]
pub struct Fixture(pub Rc<RefCell<Lab>>);
impl Adapter for Fixture {
    fn read(&mut self, _: Instant) -> Result<Reading, Status> {
        let mut lab = self.0.borrow_mut();
        lab.reads += 1;
        match lab.fault {
            Fault::Permission => Err(Status::PermissionRequired),
            Fault::LostReadback if lab.inputs > 0 => Err(Status::TimedOut),
            _ => Ok(lab.state.clone()),
        }
    }
    fn toggle(&mut self, expected: &Reading, deadline: Instant) -> Dispatch {
        let mut lab = self.0.borrow_mut();
        lab.attempts += 1;
        if &lab.state != expected || Instant::now() >= deadline {
            return Dispatch::Rejected(Status::StaleSnapshot);
        }
        match lab.fault {
            Fault::Reject => return Dispatch::Rejected(Status::PermissionRequired),
            Fault::NoChange => return Dispatch::Sent,
            _ => {}
        }
        lab.state.checked = !lab.state.checked;
        lab.state.revision += 1;
        lab.inputs += 1;
        if matches!(lab.fault, Fault::TimeoutAfterToggle) {
            Dispatch::Uncertain(Status::TimedOut)
        } else {
            Dispatch::Sent
        }
    }
}

/// Host-selected scenarios only. No scenario can access the real desktop.
#[derive(Clone, Copy, Default)]
pub enum Scenario {
    #[default]
    Disabled,
    Approved,
    ObserveOnly,
    Denied,
    MissingPermission,
    Timeout,
    Revoked,
}

pub fn engine(mode: Scenario) -> (Engine<Fixture>, Fixture) {
    let fixture = Fixture::default();
    let policy = Policy {
        enabled: !matches!(mode, Scenario::Disabled),
        observe: Decision::Allow,
        input: match mode {
            Scenario::ObserveOnly => Decision::Ask,
            Scenario::Denied => Decision::Deny,
            _ => Decision::Allow,
        },
        denied: matches!(mode, Scenario::Revoked),
        ttl: Duration::from_secs(60),
    };
    fixture.0.borrow_mut().fault = match mode {
        Scenario::Timeout => Fault::TimeoutAfterToggle,
        Scenario::MissingPermission => Fault::Permission,
        _ => Fault::None,
    };
    (Engine::new(fixture.clone(), target(), policy), fixture)
}

/// Process-local synthetic endpoint. There is no route to an OS adapter here.
pub struct Runtime {
    engine: Engine<Fixture>,
    oracle: Fixture,
}

impl Runtime {
    pub fn start(option: &str) -> Option<Self> {
        let (engine, oracle) = engine(match option {
            "--fixture=disabled" => Scenario::Disabled,
            "--fixture=approved" => Scenario::Approved,
            "--fixture=observe-only" => Scenario::ObserveOnly,
            "--fixture=denied" => Scenario::Denied,
            "--fixture=timeout" => Scenario::Timeout,
            "--fixture=missing-permission" => Scenario::MissingPermission,
            "--fixture=revoked" => Scenario::Revoked,
            _ => return None,
        });
        Some(Self { engine, oracle })
    }

    pub fn call(&mut self, bytes: &[u8]) -> String {
        if bytes.len() <= 65536
            && let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes)
            && value == serde_json::json!({"version":1,"request":{"op":"oracle"}})
        {
            let fixture = self.oracle.0.borrow();
            return serde_json::json!({"status":"ok","inputs":fixture.inputs,"checked":fixture.state.checked}).to_string();
        }
        serde_json::to_string(&self.engine.execute_json(bytes)).expect("serializable receipt")
    }
}

impl Endpoint for Runtime {
    fn target(&self) -> Target {
        target()
    }

    fn call(&mut self, bytes: &[u8]) -> String {
        Runtime::call(self, bytes)
    }
}
