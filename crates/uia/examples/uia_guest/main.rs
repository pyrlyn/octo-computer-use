#[cfg(windows)]
mod checks;
#[cfg(windows)]
mod fixture;

#[cfg(windows)]
fn main() {
    assert!(std::env::args().skip(1).eq(["--approved-guest"]));
    let hosted = std::env::var("RUNNER_ENVIRONMENT").as_deref() == Ok("github-hosted");
    let local = std::env::var("COMPUTERNAME").as_deref() == Ok("OCTO-WIN-QA");
    assert!(hosted || local, "dedicated guest required");
    checks::run();
}

#[cfg(not(windows))]
fn main() {
    panic!("requires a Windows guest");
}
