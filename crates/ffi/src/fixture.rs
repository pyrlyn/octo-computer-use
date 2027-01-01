use octo_core::{fixture::Runtime, session::Endpoint};
use std::{
    ffi::{CStr, CString, c_char},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr, slice,
};

pub struct OctoFixture {
    runtime: Box<dyn Endpoint>,
    reply: CString,
}

/// # Safety
/// A non-null option must be a valid C string for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn octo_fixture_new_v1(abi: u32, option: *const c_char) -> *mut OctoFixture {
    if abi != octo_core::ABI_VERSION || option.is_null() {
        return ptr::null_mut();
    }
    catch_unwind(|| {
        // SAFETY: checked non-null, caller supplies a terminated string.
        let selector = unsafe { CStr::from_ptr(option) }.to_str().ok()?;
        let runtime: Box<dyn Endpoint> = match Runtime::start(selector) {
            Some(fixture) => Box::new(fixture),
            None => octo_browser::start(selector)?,
        };
        Some(Box::into_raw(Box::new(OctoFixture {
            runtime,
            reply: CString::default(),
        })))
    })
    .ok()
    .flatten()
    .unwrap_or(ptr::null_mut())
}

/// # Safety
/// The caller exclusively owns the live handle and supplies len readable
/// bytes disjoint from the handle. Do not retain a previous result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn octo_fixture_call_v1(
    handle: *mut OctoFixture,
    bytes: *const u8,
    len: usize,
) -> *const c_char {
    if handle.is_null() || bytes.is_null() || len > 65536 {
        return ptr::null();
    }
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: non-null and bounded above, lifetime and exclusivity per header.
        let (ctx, input) = unsafe { (&mut *handle, slice::from_raw_parts(bytes, len)) };
        ctx.reply = CString::new(ctx.runtime.call(input)).ok()?;
        Some(ctx.reply.as_ptr())
    }))
    .ok()
    .flatten()
    .unwrap_or(ptr::null())
}

/// # Safety
/// Free only a live handle created by octo_fixture_new_v1, exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn octo_fixture_free_v1(handle: *mut OctoFixture) {
    if !handle.is_null() {
        // SAFETY: ownership transfers back from the caller.
        unsafe { drop(Box::from_raw(handle)) }
    }
}
