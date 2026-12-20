use super::fixture::Fixture;
use octo_core::session::*;
use octo_uia::Worker;
use std::time::{Duration, Instant};

fn observe(engine: &mut Engine<Worker>, id: &str) -> Observation {
    let reply = engine.execute(Request::Observe {
        session_id: id.into(),
    });
    assert_eq!(reply.status, Status::Ok);
    let state = reply.observation.unwrap();
    assert_eq!(state.element_id, "101");
    state
}

fn action(id: &str, state: &Observation, request: &str) -> Request {
    Request::Act {
        session_id: id.into(),
        snapshot_id: state.snapshot_id.clone(),
        element_id: state.element_id.clone(),
        request_id: request.into(),
    }
}

fn toggle(mode: &str, status: Status, outcome: Outcome) {
    println!("checking {mode}");
    let mut app = Fixture::start(mode);
    let (mut engine, id) = app.session(Decision::Allow);
    let before = observe(&mut engine, &id);
    assert!(!before.checked);
    assert_eq!(app.query(b'?'), "0 0");
    let request = action(&id, &before, "once");
    let start = Instant::now();
    let result = engine.execute(request.clone());
    assert_eq!((result.status, result.outcome), (status, Some(outcome)));
    assert_eq!(engine.execute(request), result);
    if outcome == Outcome::NotApplied {
        assert_eq!(app.query(b'?'), "0 0");
        println!("disabled control, zero attempts");
        return;
    }
    assert!(start.elapsed() >= Duration::from_millis(100));
    assert_eq!(app.line(), "attempt");
    assert_eq!(app.line(), "on");
    let after = observe(&mut engine, &id);
    assert!(after.checked);
    assert_ne!(before.snapshot_id, after.snapshot_id);
    if outcome == Outcome::Unknown {
        let blocked = engine.execute(action(&id, &after, "blocked"));
        assert_eq!(blocked.status, Status::Unverified);
        assert_eq!(blocked.outcome, Some(Outcome::NotApplied));
    } else {
        assert!(result.observation.unwrap().checked);
    }
    assert_eq!(app.query(b'?'), "1 1");
    println!("{status:?} {outcome:?}, fresh UIA off -> on, one fixture attempt");
}

fn stalled() {
    let mut first = Fixture::start("normal");
    let (mut engine, id) = first.session(Decision::Allow);
    assert!(!observe(&mut engine, &id).checked);
    assert_eq!(first.query(b'!'), "blocked");
    let start = Instant::now();
    let reply = engine.execute(Request::Observe { session_id: id });
    assert_eq!(reply.status, Status::TimedOut);
    assert!(start.elapsed() < Duration::from_secs(3));
    let mut second = Fixture::start("normal");
    let (mut other, id) = second.session(Decision::Deny);
    let state = observe(&mut other, &id);
    assert!(!state.checked);
    assert_eq!(
        other.execute(action(&id, &state, "denied")).status,
        Status::Denied
    );
    assert_eq!(second.query(b'?'), "0 0");
    assert!(first.still_blocked() && start.elapsed() < Duration::from_secs(8));
    println!("stalled window timed out, second window readable, denied input attempts=0");
}

pub fn run() {
    toggle("normal", Status::Ok, Outcome::Applied);
    toggle("disabled", Status::PermissionRequired, Outcome::NotApplied);
    toggle("late", Status::TimedOut, Outcome::Unknown);
    stalled();
}
