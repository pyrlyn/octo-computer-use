//! One Windows guest fixture bound by its host. No coordinate or focus fallback.
use super::{Worker, changed, validate};
use octo_core::session::*;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{HWND, RECT},
    System::{Com::*, Variant::VARIANT},
    UI::{
        Accessibility::*,
        HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetThreadDpiAwarenessContext,
        },
        WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId},
    },
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: last field to drop on this worker after a successful CoInitializeEx.
        unsafe { CoUninitialize() }
    }
}

struct Binding {
    root: IUIAutomationElement,
    control: IUIAutomationElement,
    frame: (u32, RECT),
    bounds: RECT,
    enabled: bool,
    revision: u64,
}

struct Provider {
    uia: IUIAutomation2,
    hwnd: HWND,
    pid: u32,
    target: Target,
    bound: Option<Binding>,
    active: Box<dyn Fn() -> bool>,
    _apartment: Apartment,
}

fn status(e: windows::core::Error) -> Status {
    match e.code().0 as u32 {
        0x80070005 => Status::PermissionRequired,
        0x80131505 | 0x800705b4 => Status::TimedOut,
        _ => Status::Unsupported,
    }
}

/// The host owns the exact unlocked synthetic window for the session. Its
/// predicate must become false on close, recreation or authorization loss.
pub fn session(
    hwnd: isize,
    pid: u32,
    policy: Policy,
    active: impl Fn() -> bool + Send + 'static,
) -> Result<(Engine<Worker>, Target), Status> {
    policy.permitted(false)?;
    if pid == 0 || hwnd == 0 || !active() {
        return Err(Status::Denied);
    }
    let target = Target {
        app: format!("octo.windows.{pid}"),
        window: format!("settings.{hwnd}"),
    };
    let id = target.clone();
    let worker = Worker::start(move || {
        // SAFETY: a private MTA thread owns the UIA client and all element pointers.
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .map_err(status)?;
            let apartment = Apartment;
            let uia: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).map_err(status)?;
            uia.SetAutoSetFocus(false).map_err(status)?;
            uia.SetConnectionTimeout(250).map_err(status)?;
            uia.SetTransactionTimeout(300).map_err(status)?;
            Ok(Provider {
                uia,
                hwnd: HWND(hwnd as _),
                pid,
                target: id,
                bound: None,
                active: Box::new(active),
                _apartment: apartment,
            })
        }
    });
    Ok((Engine::new(worker, target.clone(), policy), target))
}
impl Provider {
    fn fence(&self, d: Instant) -> Result<(u32, RECT), Status> {
        if Instant::now() >= d {
            return Err(Status::TimedOut);
        }
        if !(self.active)() {
            return Err(Status::Denied);
        }
        // SAFETY: system validates the opaque HWND. PID is written to a live local.
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(self.hwnd, Some(&mut pid));
            if pid != self.pid {
                return Err(Status::TargetChanged);
            }
            if GetForegroundWindow() != self.hwnd {
                return Err(Status::FocusLost);
            }
            let dpi = GetDpiForWindow(self.hwnd);
            if dpi == 0 {
                return Err(Status::Unsupported);
            }
            let mut rect = RECT::default();
            // A DPI-unaware caller can round consecutive physical edges to
            // the same logical coordinate. Restore the worker even on error.
            let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            if previous.0.is_null() {
                return Err(Status::Unsupported);
            }
            let result = GetWindowRect(self.hwnd, &mut rect);
            if SetThreadDpiAwarenessContext(previous).0.is_null() {
                return Err(Status::Unsupported);
            }
            result.map_err(status)?;
            Ok((dpi, rect))
        }
    }
    fn inspect(
        &mut self,
        d: Instant,
    ) -> Result<(Reading, IUIAutomationTogglePattern, bool), Status> {
        let frame = self.fence(d)?;
        // SAFETY: UIA calls run on the owning apartment. No pointer crosses threads.
        unsafe {
            let root = self.uia.ElementFromHandle(self.hwnd).map_err(status)?;
            let predicate = self
                .uia
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from("101"))
                .map_err(status)?;
            let matches = root
                .FindAll(TreeScope_Descendants, &predicate)
                .map_err(status)?;
            if matches.Length().map_err(status)? != 1 {
                return Err(Status::TargetChanged);
            }
            let control = matches.GetElement(0).map_err(status)?;
            if control.CurrentProcessId().map_err(status)? as u32 != self.pid
                || control.CurrentControlType().map_err(status)? != UIA_CheckBoxControlTypeId
            {
                return Err(Status::TargetChanged);
            }
            if let Some(previous) = &self.bound
                && (!self
                    .uia
                    .CompareElements(&previous.root, &root)
                    .map_err(status)?
                    .as_bool()
                    || !self
                        .uia
                        .CompareElements(&previous.control, &control)
                        .map_err(status)?
                        .as_bool())
            {
                return Err(Status::TargetChanged);
            }
            let pattern: IUIAutomationTogglePattern = control
                .GetCurrentPatternAs(UIA_TogglePatternId)
                .map_err(status)?;
            let value = pattern.CurrentToggleState().map_err(status)?;
            if value != ToggleState_On && value != ToggleState_Off {
                return Err(Status::Unsupported);
            }
            let enabled = control.CurrentIsEnabled().map_err(status)?.as_bool();
            let bounds = control.CurrentBoundingRectangle().map_err(status)?;
            if self.fence(d)? != frame {
                return Err(Status::StaleSnapshot);
            }
            let revision = self.bound.as_ref().map_or(1, |previous| {
                previous.revision
                    + u64::from(
                        previous.frame != frame
                            || previous.bounds != bounds
                            || previous.enabled != enabled,
                    )
            });
            self.bound = Some(Binding {
                root,
                control,
                frame,
                bounds,
                enabled,
                revision,
            });
            Ok((
                Reading {
                    target: self.target.clone(),
                    revision,
                    element_id: "101".into(),
                    focused: true,
                    checked: value == ToggleState_On,
                },
                pattern,
                enabled,
            ))
        }
    }
}
impl Adapter for Provider {
    fn read(&mut self, d: Instant) -> Result<Reading, Status> {
        Ok(self.inspect(d)?.0)
    }
    fn toggle(&mut self, expected: &Reading, d: Instant) -> Dispatch {
        let (r, pattern, enabled) = match self.inspect(d) {
            Ok(info) => info,
            Err(s) => return Dispatch::Rejected(s),
        };
        if let Err(s) = validate(expected, &r, enabled) {
            return Dispatch::Rejected(s);
        }
        // SAFETY: revalidated the exact UIA control above. This is the only dispatch.
        if let Err(e) = unsafe { pattern.Toggle() } {
            return Dispatch::Uncertain(status(e));
        }
        while Instant::now() < d {
            match self
                .inspect(d)
                .and_then(|(r, _, enabled)| changed(expected, &r, enabled))
            {
                Ok(true) => return Dispatch::Sent,
                Ok(false) => std::thread::sleep(Duration::from_millis(15)),
                Err(s) => return Dispatch::Uncertain(s),
            }
        }
        Dispatch::Uncertain(Status::TimedOut)
    }
}
