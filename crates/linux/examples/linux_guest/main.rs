//! Explicit guest QA. Never takes a PID, executable, bus name or object path.
#[cfg(target_os = "linux")]
mod check;
#[cfg(target_os = "linux")]
mod stream;

#[cfg(target_os = "linux")]
fn main() {
    let mut args = std::env::args().skip(1);
    assert_eq!(args.next().as_deref(), Some("--approved-guest"));
    let mode = args.next();
    assert!(args.next().is_none());
    check::run(mode.as_deref());
}
#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("requires an authorized Linux VM")
}
