//! Explicit guest QA. Never takes a PID, executable, bus name or object path.
#[cfg(target_os = "linux")]
mod check;

#[cfg(target_os = "linux")]
fn main() {
    assert!(std::env::args().skip(1).eq(["--approved-guest"]));
    check::run();
}
#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("requires an authorized Linux VM")
}
