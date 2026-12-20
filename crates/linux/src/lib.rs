//! No fallback between window systems. Observation, input and capture are
//! separate host decisions. Portal closure is terminal for the entire grant.
#![forbid(unsafe_code)]
use octo_core::session::*;
use serde::Serialize;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[cfg(target_os = "linux")]
pub mod native;

#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Desktop {
    GnomeWayland,
    KdeWayland,
    X11,
    Unsupported,
}
impl Desktop {
    pub fn detect(session: &str, desktop: &str) -> Self {
        let mut names = desktop.split(':');
        match session {
            "x11" => Self::X11,
            "wayland" => match (
                names.clone().any(|s| s.eq_ignore_ascii_case("gnome")),
                names.any(|s| s.eq_ignore_ascii_case("kde")),
            ) {
                (true, false) => Self::GnomeWayland,
                (false, true) => Self::KdeWayland,
                _ => Self::Unsupported,
            },
            _ => Self::Unsupported,
        }
    }
}

#[derive(Clone, Serialize, Debug)]
pub struct Readiness {
    pub desktop: Desktop,
    pub at_spi: bool,
    pub observation: Status,
    pub input: Status,
    pub capture: Status,
}

/// One non-renewable session. Construct a fresh one only after a new grant.
#[derive(Clone)]
pub struct Grant {
    closed: Arc<AtomicBool>,
    watching: Arc<AtomicBool>,
    target: Target,
    desktop: Desktop,
    capture: Decision,
}

impl Grant {
    pub fn approved(target: Target, desktop: Desktop, capture: Decision) -> Result<Self, Status> {
        if desktop == Desktop::Unsupported {
            return Err(Status::Unsupported);
        }
        Ok(Self {
            target,
            desktop,
            capture,
            closed: Arc::new(AtomicBool::new(false)),
            watching: Arc::new(AtomicBool::new(desktop == Desktop::X11)),
        })
    }
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
    }
    pub fn check(&self, target: &Target) -> Result<(), Status> {
        if self.closed.load(Ordering::Acquire) || !self.watching.load(Ordering::Acquire) {
            return Err(Status::PermissionRequired);
        }
        if target != &self.target {
            return Err(Status::TargetChanged);
        }
        Ok(())
    }
    pub fn readiness(&self, p: &Policy, at_spi: bool, action: bool) -> Readiness {
        let status = |input| -> Result<(), Status> {
            p.permitted(input)?;
            self.check(&self.target)?;
            if !at_spi || (input && !action) {
                return Err(Status::Unsupported);
            }
            Ok(())
        };
        Readiness {
            desktop: self.desktop,
            at_spi,
            observation: status(false).err().unwrap_or(Status::Ok),
            input: status(true).err().unwrap_or(Status::Ok),
            capture: self
                .can_capture(p, &self.target)
                .err()
                .unwrap_or(Status::Ok),
        }
    }
    pub fn can_capture(&self, p: &Policy, target: &Target) -> Result<(), Status> {
        p.permitted(false)?;
        self.check(target)?;
        match self.capture {
            Decision::Allow => Ok(()),
            Decision::Ask => Err(Status::ApprovalRequired),
            Decision::Deny => Err(Status::Denied),
        }
    }
    pub fn session<A: Adapter>(&self, adapter: A, policy: Policy) -> Session<A> {
        Session {
            engine: Engine::new(adapter, self.target.clone(), policy),
            grant: self.clone(),
        }
    }
}
pub struct Session<A: Adapter> {
    engine: Engine<A>,
    grant: Grant,
}
impl<A: Adapter> Session<A> {
    pub fn execute(&mut self, r: Request) -> Reply {
        let action = matches!(r, Request::Act { .. });
        let closing = matches!(r, Request::Close { .. });
        if let Err(s) = self.grant.check(&self.grant.target) {
            self.engine.revoke();
            let mut reply = Reply::new(s);
            if let Request::Act { request_id, .. } = r {
                reply.request_id = Some(request_id);
                reply.outcome = Some(Outcome::NotApplied);
            }
            return reply;
        }
        let reply = self.engine.execute(r);
        // A successful close intentionally invalidates its own grant. Do not
        // replace the close receipt with a post-dispatch permission error.
        if closing && reply.status == Status::Ok {
            self.grant.close();
            return reply;
        }
        if let Err(s) = self.grant.check(&self.grant.target) {
            self.engine.revoke();
            return Reply {
                request_id: reply.request_id,
                outcome: action.then_some(Outcome::Unknown),
                ..Reply::new(s)
            };
        }
        reply
    }
}

pub fn checked_text(text: &str) -> Result<bool, Status> {
    match text {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(Status::Unsupported),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use octo_core::fixture::*;
    use std::time::Duration;
    fn policy() -> Policy {
        Policy {
            enabled: true,
            observe: Decision::Allow,
            input: Decision::Allow,
            ttl: Duration::from_secs(10),
            ..Policy::default()
        }
    }
    #[test]
    fn close_acknowledges_only_the_bound_session_and_revokes_the_grant() {
        let grant = Grant::approved(target(), Desktop::X11, Decision::Allow).unwrap();
        let mut session = grant.session(Fixture::default(), policy());
        let id = session
            .execute(Request::Open { target: target() })
            .session_id
            .unwrap();
        let close = |session_id| Request::Close { session_id };
        assert_eq!(
            session.execute(close("wrong".into())).status,
            Status::SessionExpired
        );
        assert_eq!(grant.check(&target()), Ok(()));
        assert_eq!(session.execute(close(id.clone())).status, Status::Ok);
        assert_eq!(
            grant.can_capture(&policy(), &target()),
            Err(Status::PermissionRequired)
        );
        assert_eq!(
            session.execute(Request::Observe { session_id: id }).status,
            Status::PermissionRequired
        );
    }
    #[test]
    fn exact_text_only() {
        assert_eq!(checked_text("on"), Ok(true));
        assert_eq!(checked_text("off"), Ok(false));
        assert_eq!(checked_text("one"), Err(Status::Unsupported));
    }
    #[test]
    fn no_fallback_or_inferred_access() {
        assert_eq!(Desktop::detect("wayland", "other"), Desktop::Unsupported);
        assert_eq!(
            Desktop::detect("wayland", "GNOME:KDE"),
            Desktop::Unsupported
        );
        for (s, name, d) in [
            ("wayland", "ubuntu:GNOME", Desktop::GnomeWayland),
            ("wayland", "KDE", Desktop::KdeWayland),
            ("x11", "KDE", Desktop::X11),
        ] {
            assert_eq!(Desktop::detect(s, name), d);
            let grant = Grant::approved(target(), d, Decision::Deny).unwrap();
            if d != Desktop::X11 {
                assert_eq!(grant.check(&target()), Err(Status::PermissionRequired));
                grant.watching.store(true, Ordering::Release);
            }
            let report = grant.readiness(&policy(), true, false);
            assert_eq!(
                (report.observation, report.input, report.capture),
                (Status::Ok, Status::Unsupported, Status::Denied)
            );
            assert_eq!(
                grant.check(&Target {
                    window: "other".into(),
                    ..target()
                }),
                Err(Status::TargetChanged)
            );
        }
    }
    #[test]
    fn close_stops_input_and_capture_and_reauthorization_needs_a_new_snapshot() {
        let approve = || Grant::approved(target(), Desktop::GnomeWayland, Decision::Allow).unwrap();
        let grant = approve();
        grant.watching.store(true, Ordering::Release);
        let fixture = Fixture::default();
        let start = |g: &Grant| {
            let mut s = g.session(fixture.clone(), policy());
            let session_id = s
                .execute(Request::Open { target: target() })
                .session_id
                .unwrap();
            let o = s
                .execute(Request::Observe {
                    session_id: session_id.clone(),
                })
                .observation
                .unwrap();
            (s, session_id, o)
        };
        let (mut s, id, o) = start(&grant);
        let act = |session_id| Request::Act {
            session_id,
            snapshot_id: o.snapshot_id.clone(),
            element_id: o.element_id.clone(),
            request_id: "once".into(),
        };
        grant.close();
        assert_eq!(s.execute(act(id)).status, Status::PermissionRequired);
        assert_eq!(
            grant.can_capture(&policy(), &target()),
            Err(Status::PermissionRequired)
        );
        let (mut new, id2, o2) = {
            let fresh = approve();
            fresh.watching.store(true, Ordering::Release);
            start(&fresh)
        };
        assert_ne!(o2.snapshot_id, o.snapshot_id);
        assert_eq!(new.execute(act(id2)).status, Status::StaleSnapshot);
        assert_eq!(fixture.0.borrow().attempts, 0);
    }
}
