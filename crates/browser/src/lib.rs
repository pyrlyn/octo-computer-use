//! Only the bundled synthetic page in an ephemeral headless browser.
#![forbid(unsafe_code)]
mod host;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod page;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod pipe;
pub use host::start;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub use page::Browser;
