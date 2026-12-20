//! Rust AX boundary for the pinned synthetic app. Intended only for an
//! explicitly authorized, unlocked guest. Never requests OS permission.
use accessibility_sys::*;
use core_foundation::{
    base::{CFType, TCFType},
    boolean::CFBoolean,
    number::CFNumber,
    string::CFString,
};
use core_foundation_sys::{array::*, base::*, runloop::*, string::CFStringRef};
use octo_core::session::*;
use std::{ffi::c_void, ptr, time::Instant};

fn raw(element: &CFType) -> AXUIElementRef {
    element.as_CFTypeRef().cast_mut().cast()
}
fn check(code: i32) -> Result<(), Status> {
    if code == 0 {
        Ok(())
    } else if code == kAXErrorAPIDisabled {
        Err(Status::PermissionRequired)
    } else if code == kAXErrorNoValue || code == kAXErrorAttributeUnsupported {
        Err(Status::Unsupported)
    } else if code == kAXErrorCannotComplete {
        Err(Status::TimedOut)
    } else {
        Err(Status::TargetChanged)
    }
}

fn prepare(element: &CFType, deadline: Instant) -> Result<(), Status> {
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .as_secs_f32();
    if remaining <= 0.001 {
        return Err(Status::TimedOut);
    }
    // SAFETY: the private binding accepts only retained AX elements.
    unsafe {
        if !AXIsProcessTrusted() {
            return Err(Status::PermissionRequired);
        }
        check(AXUIElementSetMessagingTimeout(
            raw(element),
            remaining.min(0.2),
        ))
    }
}

fn attr(element: &CFType, name: &str, deadline: Instant) -> Result<CFType, Status> {
    prepare(element, deadline)?;
    let mut out = ptr::null();
    // SAFETY: copy returns an owned value on success.
    unsafe {
        check(AXUIElementCopyAttributeValue(
            raw(element),
            CFString::new(name).as_concrete_TypeRef(),
            &mut out,
        ))?;
        if out.is_null() {
            return Err(Status::TargetChanged);
        }
        Ok(CFType::wrap_under_create_rule(out))
    }
}

fn unique(
    parent: &CFType,
    list: &str,
    identifier: &str,
    deadline: Instant,
) -> Result<CFType, Status> {
    let values = attr(parent, list, deadline)?;
    let mut matched = None;
    // SAFETY: validate the array and all element type IDs before using AX.
    unsafe {
        if values.type_of() != CFArrayGetTypeID() {
            return Err(Status::TargetChanged);
        }
        let array = values.as_CFTypeRef().cast();
        let count = CFArrayGetCount(array);
        if !(1..=32).contains(&count) {
            return Err(Status::TargetChanged);
        }
        for i in 0..count {
            let item = CFType::wrap_under_get_rule(CFArrayGetValueAtIndex(array, i));
            if item.type_of() != AXUIElementGetTypeID() {
                return Err(Status::TargetChanged);
            }
            let id = match attr(&item, "AXIdentifier", deadline) {
                Ok(value) => value,
                Err(Status::Unsupported) => continue,
                Err(status) => return Err(status),
            };
            if id.downcast::<CFString>() == Some(CFString::new(identifier))
                && matched.replace(item).is_some()
            {
                return Err(Status::TargetChanged);
            }
        }
    }
    matched.ok_or(Status::TargetChanged)
}

// arm64 CGPoint and CGSize are pairs of CGFloat (f64). Keep both
// window and control bounds in the same AX screen coordinate space.
fn pair(element: &CFType, name: &str, kind: AXValueType, d: Instant) -> Result<[f64; 2], Status> {
    let value = attr(element, name, d)?;
    let mut result = [0.0_f64; 2];
    let raw = value.as_CFTypeRef().cast_mut().cast();
    // SAFETY: validate the CF type, AX subtype and matching output layout.
    unsafe {
        if value.type_of() != AXValueGetTypeID()
            || (kind != kAXValueTypeCGPoint && kind != kAXValueTypeCGSize)
            || AXValueGetType(raw) != kind
            || !AXValueGetValue(raw, kind, result.as_mut_ptr().cast())
            || !result.iter().all(|v| v.is_finite())
        {
            return Err(Status::Unsupported);
        }
    }
    Ok(result)
}

fn bounds(element: &CFType, d: Instant) -> Result<[[f64; 2]; 2], Status> {
    let origin = pair(element, "AXPosition", kAXValueTypeCGPoint, d)?;
    let size = pair(element, "AXSize", kAXValueTypeCGSize, d)?;
    if size.iter().any(|v| *v <= 0.) {
        return Err(Status::TargetChanged);
    }
    Ok([origin, size])
}

struct Binding {
    geometry: [[[f64; 2]; 2]; 2],
    revision: u64,
    window: CFType,
    control: CFType,
}
pub struct Guest {
    pid: i32,
    app: CFType,
    binding: Option<Binding>,
    // Host must check guest authorization, unlocked state and child lifetime.
    authorized: Box<dyn Fn() -> bool>,
}

impl Guest {
    /// The embedding guest supplies the exact synthetic child PID and a
    /// revocable check covering that child's lifetime and the unlocked guest.
    pub fn session(
        pid: i32,
        policy: Policy,
        authorized: impl Fn() -> bool + 'static,
    ) -> Result<(Engine<Self>, Target), Status> {
        if pid <= 0 || !authorized() {
            return Err(Status::Denied);
        }
        policy.permitted(false)?;
        // SAFETY: an application element is owned under the create rule.
        let app = unsafe {
            if !AXIsProcessTrusted() {
                return Err(Status::PermissionRequired);
            }
            let value = AXUIElementCreateApplication(pid);
            if value.is_null() {
                return Err(Status::TargetChanged);
            }
            CFType::wrap_under_create_rule(value.cast())
        };
        let guest = Self {
            pid,
            app,
            binding: None,
            authorized: Box::new(authorized),
        };
        let target = guest.target();
        Ok((Engine::new(guest, target.clone(), policy), target))
    }
    fn target(&self) -> Target {
        Target {
            app: format!("octo.guest.{}", self.pid),
            window: "octo.Settings".into(),
        }
    }
}

impl Adapter for Guest {
    fn read(&mut self, d: Instant) -> Result<Reading, Status> {
        if !(self.authorized)() {
            return Err(Status::Denied);
        }
        let window = unique(&self.app, "AXWindows", "octo.Settings", d)?;
        if !attr(&self.app, "AXFrontmost", d)?
            .downcast::<CFBoolean>()
            .is_some_and(bool::from)
            || attr(&self.app, "AXFocusedWindow", d)? != window
        {
            return Err(Status::FocusLost);
        }
        let control = unique(&window, "AXChildren", "notifications", d)?;
        if let Some(old) = &self.binding
            && (old.window != window || old.control != control)
        {
            return Err(Status::TargetChanged);
        }
        if attr(&control, "AXRole", d)?.downcast::<CFString>() != Some(CFString::new("AXCheckBox"))
        {
            return Err(Status::Unsupported);
        }
        if !attr(&control, "AXEnabled", d)?
            .downcast::<CFBoolean>()
            .is_some_and(bool::from)
        {
            return Err(Status::Denied);
        }
        let checked = match attr(&control, "AXValue", d)?
            .downcast::<CFNumber>()
            .and_then(|v| v.to_i32())
        {
            Some(0) => false,
            Some(1) => true,
            _ => return Err(Status::Unsupported),
        };
        let geometry = [bounds(&window, d)?, bounds(&control, d)?];
        let revision = self
            .binding
            .as_ref()
            .map_or(1, |b| b.revision + u64::from(b.geometry != geometry));
        self.binding = Some(Binding {
            window,
            control,
            geometry,
            revision,
        });
        Ok(Reading {
            target: self.target(),
            revision,
            element_id: "notifications".into(),
            checked,
            focused: true,
        })
    }

    fn toggle(&mut self, expected: &Reading, d: Instant) -> Dispatch {
        let Some(bound) = &self.binding else {
            return Dispatch::Rejected(Status::StaleSnapshot);
        };
        let control = bound.control.clone();
        if !(self.authorized)() {
            return Dispatch::Rejected(Status::Denied);
        }
        if let Err(s) = prepare(&control, d) {
            return Dispatch::Rejected(s);
        }
        let watch = Watch::start(self.pid, &control);
        match self.read(d) {
            Ok(r) if &r == expected => {}
            Ok(_) => return Dispatch::Rejected(Status::StaleSnapshot),
            Err(s) => return Dispatch::Rejected(s),
        }
        if !(self.authorized)() {
            return Dispatch::Rejected(Status::Denied);
        }
        if let Err(s) = prepare(&control, d) {
            return Dispatch::Rejected(s);
        }
        // SAFETY: revalidated pinned checkbox, retained through the call.
        if let Err(s) = check(unsafe {
            AXUIElementPerformAction(
                raw(&control),
                CFString::new("AXPress").as_concrete_TypeRef(),
            )
        }) {
            return Dispatch::Uncertain(s);
        }
        match super::await_change(
            expected,
            d,
            |time| {
                if watch.is_some() {
                    // SAFETY: run only this thread's run loop for the bounded interval.
                    unsafe {
                        CFRunLoopRunInMode(kCFRunLoopDefaultMode, time.as_secs_f64(), 1);
                    }
                } else {
                    std::thread::sleep(time);
                }
            },
            || self.read(d),
        ) {
            Ok(()) => Dispatch::Sent,
            Err(s) => Dispatch::Uncertain(s),
        }
    }
    fn close(&mut self) {
        self.binding = None;
        self.authorized = Box::new(|| false);
    }
}

// A synchronous, stack-scoped registration. No event payload is recorded.
struct Watch(AXObserverRef);
unsafe extern "C" fn wake(_: AXObserverRef, _: AXUIElementRef, _: CFStringRef, _: *mut c_void) {}
impl Watch {
    fn start(pid: i32, element: &CFType) -> Option<Self> {
        let mut observer = ptr::null_mut();
        // SAFETY: no context pointer, owned observer, retained element.
        unsafe {
            check(AXObserverCreate(pid, wake, &mut observer)).ok()?;
            let watch = Self(observer);
            check(AXObserverAddNotification(
                observer,
                raw(element),
                CFString::new("AXValueChanged").as_concrete_TypeRef(),
                ptr::null_mut(),
            ))
            .ok()?;
            CFRunLoopAddSource(
                CFRunLoopGetCurrent(),
                AXObserverGetRunLoopSource(observer),
                kCFRunLoopDefaultMode,
            );
            Some(watch)
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: releasing the observer removes its registrations.
        unsafe {
            CFRunLoopRemoveSource(
                CFRunLoopGetCurrent(),
                AXObserverGetRunLoopSource(self.0),
                kCFRunLoopDefaultMode,
            );
            CFRelease(self.0.cast());
        }
    }
}
