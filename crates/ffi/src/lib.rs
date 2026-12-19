use std::ffi::c_char;

// SAFETY: these names are reserved by the Octo C ABI header.
#[unsafe(no_mangle)]
pub extern "C" fn octo_abi_version() -> u32 {
    octo_core::ABI_VERSION
}

// SAFETY: the exported name is reserved, and this immutable pointer has static lifetime.
#[unsafe(no_mangle)]
pub extern "C" fn octo_capabilities_json() -> *const c_char {
    octo_core::capabilities().as_ptr()
}
