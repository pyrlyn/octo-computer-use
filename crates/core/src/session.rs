//! One bounded authority per engine. Only the embedding host constructs grants.
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub app: String,
    pub window: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Decision {
    #[default]
    Ask,
    Allow,
    Deny,
}

#[derive(Clone, Debug, Default)]
pub struct Policy {
    pub enabled: bool,
    pub observe: Decision,
    pub input: Decision,
    pub denied: bool,
    pub ttl: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Disabled,
    Denied,
    ApprovalRequired,
    PermissionRequired,
    TargetChanged,
    FocusLost,
    SessionExpired,
    StaleSnapshot,
    RequestConflict,
    InvalidRequest,
    Unsupported,
    TimedOut,
    Unverified,
    LimitReached,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Applied,
    NotApplied,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Observation {
    pub snapshot_id: String,
    pub element_id: String,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reply {
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub observation: Option<Observation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
}

impl Reply {
    pub fn new(status: Status) -> Self {
        Self {
            status,
            session_id: None,
            observation: None,
            request_id: None,
            outcome: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Open {
        target: Target,
    },
    Observe {
        session_id: String,
    },
    Act {
        session_id: String,
        request_id: String,
        snapshot_id: String,
        element_id: String,
    },
    Close {
        session_id: String,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub version: u32,
    pub request: Request,
}

/// Revision must change on replacement, transient UI and geometry changes.
/// A single named toggle is the only supported action in this slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub target: Target,
    pub revision: u64,
    pub element_id: String,
    pub checked: bool,
    pub focused: bool,
}

pub enum Dispatch {
    Rejected(Status),
    Sent,
    Uncertain(Status),
}

/// One host-selected session behind a transport. The host picks it when the process starts; a
/// request can never add or widen one.
pub trait Endpoint {
    /// The only target that `open` accepts.
    fn target(&self) -> Target;
    /// Answers one UTF-8 JSON envelope with one JSON reply.
    fn call(&mut self, bytes: &[u8]) -> String;
}

pub trait Adapter {
    fn read(&mut self, deadline: Instant) -> Result<Reading, Status>;
    /// Revalidate the exact reading at dispatch. Never retry on uncertainty.
    fn toggle(&mut self, expected: &Reading, deadline: Instant) -> Dispatch;
    fn close(&mut self) {}
}

struct Snapshot {
    id: String,
    reading: Reading,
}

pub struct Engine<A: Adapter> {
    adapter: A,
    target: Target,
    policy: Policy,
    session: Option<String>,
    expires: Instant,
    snapshot: Option<Snapshot>,
    serial: u64,
    receipts: HashMap<String, (Request, Reply)>,
}

impl<A: Adapter> Engine<A> {
    pub fn new(adapter: A, target: Target, policy: Policy) -> Self {
        Self {
            adapter,
            target,
            policy,
            session: None,
            expires: Instant::now(),
            snapshot: None,
            serial: 0,
            receipts: HashMap::new(),
        }
    }

    pub fn revoke(&mut self) {
        self.policy.denied = true;
        self.snapshot = None;
        self.receipts.clear();
        if self.session.take().is_some() {
            self.adapter.close();
        }
    }

    pub fn execute_json(&mut self, bytes: &[u8]) -> Reply {
        if bytes.len() <= 65536
            && let Ok(Envelope {
                version: 1,
                request,
            }) = serde_json::from_slice(bytes)
        {
            self.execute(request)
        } else {
            Reply::new(Status::InvalidRequest)
        }
    }

    fn session(&mut self, id: &str) -> Result<(), Status> {
        if self.policy.denied {
            return Err(Status::Denied);
        }
        if self.session.as_deref() != Some(id) {
            return Err(Status::SessionExpired);
        }
        if Instant::now() >= self.expires {
            self.revoke();
            return Err(Status::SessionExpired);
        }
        Ok(())
    }

    pub fn execute(&mut self, request: Request) -> Reply {
        use Request::*;
        match &request {
            Open { target } => {
                if let Err(s) = self.policy.permitted(false) {
                    return Reply::new(s);
                }
                if target != &self.target {
                    return Reply::new(Status::TargetChanged);
                }
                if self.session.is_some() {
                    return Reply::new(Status::RequestConflict);
                }
                self.expires = Instant::now() + self.policy.ttl.min(Duration::from_secs(300));
                let id = format!("{:016x}", RandomState::new().hash_one(self.expires));
                self.session = Some(id.clone());
                Reply {
                    session_id: Some(id),
                    ..Reply::new(Status::Ok)
                }
            }
            Close { session_id } => {
                if let Err(s) = self.session(session_id) {
                    return Reply::new(s);
                }
                self.revoke();
                Reply::new(Status::Ok)
            }
            Observe { session_id } => {
                if let Err(s) = self.session(session_id) {
                    return Reply::new(s);
                }
                self.snapshot = None;
                match self.read() {
                    Ok(reading) => Reply {
                        observation: Some(self.record(reading)),
                        ..Reply::new(Status::Ok)
                    },
                    Err(s) => Reply::new(s),
                }
            }
            Act {
                session_id,
                request_id,
                snapshot_id,
                element_id,
            } => {
                let failure = |status| Reply {
                    request_id: Some(request_id.clone()),
                    outcome: Some(Outcome::NotApplied),
                    ..Reply::new(status)
                };
                if let Err(s) = self.session(session_id) {
                    return failure(s);
                }
                if ![request_id, snapshot_id, element_id]
                    .iter()
                    .all(|s| !s.is_empty() && s.len() <= 128)
                {
                    return Reply::new(Status::InvalidRequest);
                }
                if let Some((old, receipt)) = self.receipts.get(request_id) {
                    return if old == &request {
                        receipt.clone()
                    } else {
                        failure(Status::RequestConflict)
                    };
                }
                if self.receipts.len() >= 256 {
                    return failure(Status::LimitReached);
                }
                let mut result = match self.act(snapshot_id, element_id) {
                    Ok(reply) => reply,
                    Err(status) => failure(status),
                };
                result.request_id = Some(request_id.clone());
                self.receipts
                    .insert(request_id.clone(), (request, result.clone()));
                result
            }
        }
    }

    fn deadline(&self) -> Instant {
        self.expires.min(Instant::now() + Duration::from_secs(2))
    }

    fn read(&mut self) -> Result<Reading, Status> {
        let deadline = self.deadline();
        if Instant::now() >= deadline {
            return Err(Status::SessionExpired);
        }
        let state = self.adapter.read(deadline)?;
        if Instant::now() >= deadline {
            return Err(Status::TimedOut);
        }
        if state.target != self.target {
            return Err(Status::TargetChanged);
        }
        if !state.focused {
            return Err(Status::FocusLost);
        }
        Ok(state)
    }

    fn record(&mut self, reading: Reading) -> Observation {
        self.serial += 1;
        let id = format!("{}-{}", self.session.as_deref().unwrap(), self.serial);
        let view = Observation {
            snapshot_id: id.clone(),
            element_id: reading.element_id.clone(),
            checked: reading.checked,
        };
        self.snapshot = Some(Snapshot { id, reading });
        view
    }

    fn act(&mut self, id: &str, element: &str) -> Result<Reply, Status> {
        self.policy.permitted(true)?;
        let before = self.snapshot.take().ok_or(Status::StaleSnapshot)?;
        if before.id != id {
            return Err(Status::StaleSnapshot);
        }
        if before.reading.element_id != element {
            return Err(Status::Unsupported);
        }
        if self.read()? != before.reading {
            return Err(Status::StaleSnapshot);
        }
        let deadline = self.deadline();
        if Instant::now() >= deadline {
            return Err(Status::SessionExpired);
        }
        let unknown = |status| Reply {
            outcome: Some(Outcome::Unknown),
            ..Reply::new(status)
        };
        match self.adapter.toggle(&before.reading, deadline) {
            Dispatch::Rejected(s) => return Err(s),
            Dispatch::Uncertain(s) => return Ok(unknown(s)),
            Dispatch::Sent => {}
        }
        match self.read() {
            Ok(after) if after.element_id == element && after.checked != before.reading.checked => {
                Ok(Reply {
                    observation: Some(self.record(after)),
                    outcome: Some(Outcome::Applied),
                    ..Reply::new(Status::Ok)
                })
            }
            Ok(_) => Ok(unknown(Status::Unverified)),
            Err(s) => Ok(unknown(s)),
        }
    }
}

impl<A: Adapter> Drop for Engine<A> {
    fn drop(&mut self) {
        self.revoke();
    }
}

impl Policy {
    pub fn permitted(&self, input: bool) -> Result<(), Status> {
        let p = self;
        if p.denied || p.observe == Decision::Deny || (input && p.input == Decision::Deny) {
            return Err(Status::Denied);
        }
        if !p.enabled {
            return Err(Status::Disabled);
        }
        if p.observe != Decision::Allow || (input && p.input != Decision::Allow) {
            return Err(Status::ApprovalRequired);
        }
        Ok(())
    }
}
