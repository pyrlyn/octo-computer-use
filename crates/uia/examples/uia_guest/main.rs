#[cfg(windows)]
mod checks;
#[cfg(windows)]
mod fixture;

#[cfg(windows)]
fn main() {
    let dual = std::env::args().skip(1).eq(["--approved-guest", "--dual"]);
    assert!(dual || std::env::args().skip(1).eq(["--approved-guest"]));
    let hosted = std::env::var("RUNNER_ENVIRONMENT").as_deref() == Ok("github-hosted");
    let local = std::env::var("COMPUTERNAME").as_deref() == Ok("OCTO-WIN-QA");
    assert!(hosted || local, "dedicated guest required");
    checks::run(dual);
}

#[cfg(not(windows))]
fn main() {
    panic!("requires a Windows guest");
}
