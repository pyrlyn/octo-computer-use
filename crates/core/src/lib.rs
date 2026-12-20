#![forbid(unsafe_code)]

use std::ffi::CStr;

pub const ABI_VERSION: u32 = 1;

/// The first slice has no native adapters enabled; never imply that it does.
pub fn capabilities() -> &'static CStr {
    c"{\"abi_version\":1,\"adapters\":[],\"live_input\":false}"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_does_not_claim_live_input() {
        let value = capabilities().to_str().unwrap();
        assert_eq!(
            value,
            format!(r#"{{"abi_version":{ABI_VERSION},"adapters":[],"live_input":false}}"#)
        );
    }
}

pub mod fixture;
pub mod session;
