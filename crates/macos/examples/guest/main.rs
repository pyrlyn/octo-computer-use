//! Explicit foreground QA only. No desktop adapter is registered by this example.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod lab;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn main() {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [mode] if mode == "--foreground-ax" => lab::acceptance(),
        [mode] if mode == "--expect-no-ax" => lab::denial(),
        #[cfg(feature = "guest-capture")]
        [mode] if mode == "--foreground-capture" => lab::screen::acceptance(),
        #[cfg(feature = "guest-capture")]
        [mode] if mode == "--expect-no-capture" => lab::screen::denial(),
        _ => panic!("explicit guest test mode required"),
    }
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
fn main() {
    panic!("requires an authorized Apple Silicon guest")
}
