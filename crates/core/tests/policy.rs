use octo_core::{fixture::*, session::*};
use std::time::Duration;

fn open(e: &mut Engine<Fixture>) -> Reply {
    e.execute(Request::Open { target: target() })
}
fn observe(e: &mut Engine<Fixture>, id: &str) -> Reply {
    e.execute(Request::Observe {
        session_id: id.into(),
    })
}
fn ready(mode: Scenario) -> (Engine<Fixture>, Fixture, Request) {
    let (mut e, f) = engine(mode);
    let id = open(&mut e).session_id.unwrap();
    let o = observe(&mut e, &id).observation.unwrap();
    assert!(!o.checked);
    (
        e,
        f,
        Request::Act {
            session_id: id,
            request_id: "1".into(),
            snapshot_id: o.snapshot_id,
            element_id: o.element_id,
        },
    )
}

#[test]
fn policy_precedes_adapter_calls() {
    for (mode, status) in [
        (Scenario::Disabled, Status::Disabled),
        (Scenario::Revoked, Status::Denied),
    ] {
        let (mut e, f) = engine(mode);
        assert_eq!(open(&mut e).status, status);
        assert_eq!(f.0.borrow().reads, 0);
    }
    let (mut e, f) = engine(Scenario::Approved);
    for wrong in [
        Target {
            app: "other".into(),
            ..target()
        },
        Target {
            window: "other".into(),
            ..target()
        },
    ] {
        assert_eq!(
            e.execute(Request::Open { target: wrong }).status,
            Status::TargetChanged
        );
    }
    assert_eq!(f.0.borrow().reads, 0);
    for (mode, s) in [
        (Scenario::ObserveOnly, Status::ApprovalRequired),
        (Scenario::Denied, Status::Denied),
    ] {
        let (mut e, f, a) = ready(mode);
        assert_eq!(e.execute(a).status, s);
        assert_eq!((f.0.borrow().reads, f.0.borrow().attempts), (1, 0));
    }
    let (mut e, f, a) = ready(Scenario::Approved);
    e.revoke();
    assert_eq!(e.execute(a).status, Status::Denied);
    assert_eq!(f.0.borrow().attempts, 0);
}

#[test]
fn target_focus_and_stale_state_stop_before_dispatch() {
    for s in [
        Status::TargetChanged,
        Status::FocusLost,
        Status::StaleSnapshot,
        Status::PermissionRequired,
    ] {
        let (mut e, f, a) = ready(Scenario::Approved);
        match s {
            Status::TargetChanged => f.0.borrow_mut().state.target.window = "other".into(),
            Status::FocusLost => f.0.borrow_mut().state.focused = false,
            Status::StaleSnapshot => f.0.borrow_mut().state.revision += 1,
            _ => f.0.borrow_mut().fault = Fault::Permission,
        }
        let r = e.execute(a);
        assert_eq!((r.status, r.outcome), (s, Some(Outcome::NotApplied)));
        assert_eq!(f.0.borrow().attempts, 0);
    }
}

#[test]
fn receipts_and_oracle_are_independent() {
    for (fault, status, outcome, inputs) in [
        (Fault::None, Status::Ok, Outcome::Applied, 1),
        (Fault::NoChange, Status::Unverified, Outcome::Unknown, 0),
        (Fault::LostReadback, Status::TimedOut, Outcome::Unknown, 1),
        (
            Fault::TimeoutAfterToggle,
            Status::TimedOut,
            Outcome::Unknown,
            1,
        ),
        (
            Fault::Reject,
            Status::PermissionRequired,
            Outcome::NotApplied,
            0,
        ),
    ] {
        let (mut e, f, mut a) = ready(Scenario::Approved);
        f.0.borrow_mut().fault = fault;
        let result = e.execute(a.clone());
        assert_eq!((result.status, result.outcome), (status, Some(outcome)));
        assert_eq!(
            result.observation.as_ref().map(|o| o.checked),
            (outcome == Outcome::Applied).then_some(true)
        );
        assert_eq!(e.execute(a.clone()), result);
        if let Request::Act { element_id, .. } = &mut a {
            *element_id = "changed".into();
        }
        assert_eq!(e.execute(a).status, Status::RequestConflict);
        let lab = f.0.borrow();
        assert_eq!(
            (lab.state.checked, lab.inputs, lab.attempts),
            (inputs == 1, inputs, 1)
        );
    }
}

#[test]
fn expired_closed_and_superseded_requests() {
    let f = Fixture::default();
    let mut e = Engine::new(
        f.clone(),
        target(),
        Policy {
            enabled: true,
            observe: Decision::Allow,
            ttl: Duration::ZERO,
            ..Policy::default()
        },
    );
    let id = open(&mut e).session_id.unwrap();
    assert_eq!(observe(&mut e, &id).status, Status::SessionExpired);
    assert_eq!(f.0.borrow().reads, 0);
    // The grant ended with the session. Only a new engine can open another one.
    assert_eq!(open(&mut e).status, Status::Denied);
    assert_eq!(observe(&mut e, &id).status, Status::Denied);
    let (mut e, f, a) = ready(Scenario::Approved);
    let Request::Act { session_id, .. } = &a else {
        unreachable!()
    };
    assert_eq!(observe(&mut e, "unknown").status, Status::SessionExpired);
    observe(&mut e, session_id);
    assert_eq!(e.execute(a.clone()).status, Status::StaleSnapshot);
    assert_eq!(
        e.execute(Request::Close {
            session_id: session_id.clone()
        })
        .status,
        Status::Ok
    );
    assert_eq!(e.execute(a).status, Status::Denied);
    assert_eq!(open(&mut e).status, Status::Denied);
    assert_eq!(f.0.borrow().attempts, 0);
    let (mut e, _) = engine(Scenario::Approved);
    assert_eq!(open(&mut e).status, Status::Ok);
}

#[test]
fn wire_cannot_grant_or_change_policy() {
    let (mut e, _) = engine(Scenario::Disabled);
    for invalid in [
        r#"{"version":0,"request":{"op":"observe","session_id":"x"}}"#,
        r#"{"version":1,"request":{"op":"observe","session_id":"x","allow":true}}"#,
        "{}",
    ] {
        assert_eq!(
            e.execute_json(invalid.as_bytes()).status,
            Status::InvalidRequest
        );
    }
}
