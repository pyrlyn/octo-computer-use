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
    if mode == "resize" {
        let (width, height) = size(&app.line());
        assert!(width > 350 && height > 180);
    }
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

fn size(line: &str) -> (i32, i32) {
    let (w, h) = line.split_once(' ').unwrap();
    (w.parse().unwrap(), h.parse().unwrap())
}

fn geometry() {
    use octo_windows::{PixelPoint, PixelRect, normalize_point};
    let mut app = Fixture::start("normal");
    app.reject_wrong_owner();
    let (mut engine, id) = app.session(Decision::Allow);
    let (width, height) = size(&app.query(b'1'));
    let before = observe(&mut engine, &id);
    let (wide, tall) = size(&app.query(b'2'));
    assert!(wide > width && tall > height);
    let stale = engine.execute(action(&id, &before, "resized"));
    assert_eq!(stale.status, Status::StaleSnapshot);
    assert_eq!(stale.outcome, Some(Outcome::NotApplied));
    let fresh = observe(&mut engine, &id);
    assert!(!fresh.checked);
    let mut sibling = Fixture::start("normal");
    assert_eq!(size(&sibling.query(b'1')), (width, height));
    let (mut second, second_id) = sibling.session(Decision::Deny);
    assert!(!observe(&mut second, &second_id).checked);
    assert_eq!(
        engine.execute(action(&id, &fresh, "focus")).status,
        Status::FocusLost
    );
    assert_eq!(app.query(b'?'), "0 0");
    assert_eq!(sibling.query(b'?'), "0 0");

    // Synthetic output layout using the measured Win32 frames. Never dispatch coordinates.
    let primary = PixelRect {
        left: 0,
        top: 0,
        width,
        height,
    };
    let left = PixelRect {
        left: -wide,
        top: 40,
        width: wide,
        height: tall,
    };
    let desktop = PixelRect {
        left: -wide,
        top: 0,
        width: wide + width,
        height: 40 + tall,
    };
    let map = |x, y| normalize_point(PixelPoint { x, y }, primary, desktop, &[primary, left]);
    assert!(!map(0, 0).unwrap().virtual_desktop);
    let edge = map(-wide, 40).unwrap();
    assert!(edge.virtual_desktop && edge.x == 0 && edge.y > 0);
    assert_eq!(map(-1, 39), None);
    assert_eq!(map(0, height), None);
    println!(
        "wrong PID, lost focus and stale geometry rejected, 96/144 DPI frames {width}x{height} and {wide}x{tall}, synthetic negative origin and gaps passed"
    );
}

fn output(line: &str) -> (octo_windows::PixelRect, i32, i32) {
    let values: Vec<i32> = line
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    let [left, top, right, bottom, dpi, changes] = values.try_into().unwrap();
    (
        octo_windows::PixelRect {
            left,
            top,
            width: right - left,
            height: bottom - top,
        },
        dpi,
        changes,
    )
}

fn dual_geometry() {
    use octo_windows::{PixelPoint, PixelRect, normalize_point};
    let mut app = Fixture::start("normal");
    let (primary, first, initial) = output(&app.query(b'P'));
    let (mut engine, id) = app.session(Decision::Allow);
    let before = observe(&mut engine, &id);
    assert!(!before.checked);
    let (left, next, moved) = output(&app.query(b'L'));
    assert_eq!((first, next), (96, 144));
    assert!(moved > initial && left.left < 0 && left.top > 0);
    let stale = engine.execute(action(&id, &before, "old-dpi"));
    assert_eq!(
        (stale.status, stale.outcome),
        (Status::StaleSnapshot, Some(Outcome::NotApplied))
    );
    assert_eq!(app.query(b'?'), "0 0");
    for i in 0..3 {
        let old = observe(&mut engine, &id);
        assert_eq!(app.query(b'+'), "one pixel");
        let refused = engine.execute(action(&id, &old, &format!("one-pixel-{i}")));
        assert_eq!(
            refused.status,
            Status::StaleSnapshot,
            "physical pixel change {i}"
        );
        assert_eq!(app.query(b'?'), "0 0");
    }
    let fresh = observe(&mut engine, &id);
    let applied = engine.execute(action(&id, &fresh, "new-dpi"));
    assert_eq!(
        (applied.status, applied.outcome),
        (Status::Ok, Some(Outcome::Applied))
    );
    assert_eq!(app.line(), "attempt");
    assert_eq!(app.line(), "on");
    let after = observe(&mut engine, &id);
    assert!(after.checked);
    let (returned, dpi, count) = output(&app.query(b'P'));
    assert_eq!((returned, dpi), (primary, first));
    assert!(count > moved);
    assert_eq!(
        engine.execute(action(&id, &after, "return")).status,
        Status::StaleSnapshot
    );
    assert!(observe(&mut engine, &id).checked);
    assert_eq!(app.query(b'?'), "1 1");

    let desktop = PixelRect {
        left: left.left,
        top: 0,
        width: primary.width - left.left,
        height: primary.height.max(left.top + left.height),
    };
    let map = |x, y| normalize_point(PixelPoint { x, y }, primary, desktop, &[primary, left]);
    assert!(!map(0, 0).unwrap().virtual_desktop);
    let edge = map(left.left, left.top).unwrap();
    assert!(edge.virtual_desktop && edge.x == 0 && edge.y > 0);
    assert_eq!(map(-1, left.top - 1), None);
    println!(
        "PASS real window {first} -> {next} -> {dpi} DPI, two transitions and three one-pixel changes fenced, one UIA toggle and fresh on, negative origin and gap verified"
    );
}

pub fn run(dual: bool) {
    if dual {
        dual_geometry();
    }
    geometry();
    toggle("normal", Status::Ok, Outcome::Applied);
    toggle("disabled", Status::PermissionRequired, Outcome::NotApplied);
    toggle("late", Status::TimedOut, Outcome::Unknown);
    toggle("resize", Status::StaleSnapshot, Outcome::Unknown);
    stalled();
}
