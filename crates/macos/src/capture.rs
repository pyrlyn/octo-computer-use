//! Opt-in ScreenCaptureKit bridge for the isolated guest fixture only.
//! The host supplies the selected SCWindow. Never enumerate or crop a desktop.
use octo_capture::{Evidence, Observation, Pixels, Scope, Window};
use octo_core::session::Status;
use screencapturekit::{
    async_api::AsyncSCScreenshotManager,
    prelude::{SCContentFilter, SCStreamConfiguration, SCWindow},
    screenshot_manager::CGImageExt,
};
use std::time::{Duration, Instant};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGMainDisplayID() -> u32;
}

/// Call before requesting even the window metadata from ScreenCaptureKit.
pub fn preflight() -> Result<(), Status> {
    // SAFETY: argument-free OS preflight, never requests a permission prompt.
    if unsafe { CGPreflightScreenCaptureAccess() } {
        Ok(())
    } else {
        Err(Status::PermissionRequired)
    }
}

/// The guest host binds the window ID independently when launching the
/// fixture. current_scope checks guest authorization, active session, focus,
/// lifetime and current geometry. A revoked grant must return an error.
pub struct Selection<'a> {
    pub window: &'a SCWindow,
    pub pid: i32,
    pub window_id: u32,
    pub current_scope: &'a dyn Fn() -> Result<Scope, Status>,
    pub read_ax: &'a dyn Fn() -> Result<Option<String>, Status>,
}

struct Source<'a> {
    selection: Selection<'a>,
    deadline: Instant,
}

pub fn observe(request: &Observation<'_>, selection: Selection<'_>) -> Result<Evidence, Status> {
    request.read(&Source {
        selection,
        deadline: Instant::now() + Duration::from_secs(2),
    })
}

fn verify(
    s: &Scope,
    live: &Scope,
    pid: i32,
    selected_id: u32,
    actual_id: u32,
    points: [f64; 2],
) -> Result<(), Status> {
    if pid <= 0
        || selected_id == 0
        || actual_id != selected_id
        || s.target != live.target
        || s.target.app != format!("octo.guest.{pid}")
        || s.target.window != "octo.Settings"
    {
        return Err(Status::TargetChanged);
    }
    if s != live
        || !matches!(s.scale, 1 | 2)
        || points[0] * f64::from(s.scale) != f64::from(s.width)
        || points[1] * f64::from(s.scale) != f64::from(s.height)
    {
        return Err(Status::StaleSnapshot);
    }
    Ok(())
}

impl Window for Source<'_> {
    fn authorization(&self, s: &Scope) -> Result<(), Status> {
        if Instant::now() >= self.deadline {
            return Err(Status::TimedOut);
        }
        let selected = &self.selection;
        let live = (selected.current_scope)()?;
        let win = selected.window;
        if win.owning_application().map(|app| app.process_id()) != Some(selected.pid)
            || !win.is_on_screen()
            || win.title().as_deref() != Some("Octo Fixture Settings")
        {
            return Err(Status::TargetChanged);
        }
        let size = win.frame().size;
        verify(
            s,
            &live,
            selected.pid,
            selected.window_id,
            win.window_id(),
            [size.width, size.height],
        )
    }
    fn accessibility(&self, _: &Scope) -> Result<Option<String>, Status> {
        (self.selection.read_ax)()
    }
    fn capture_authorized(&self, _: &Scope) -> Result<(), Status> {
        preflight()
    }
    fn frame(&self, s: &Scope) -> Result<Pixels, Status> {
        // Initialize CoreGraphics for a command-line embedding without
        // NSApplication before ScreenCaptureKit touches the window server.
        // SAFETY: this queries a display ID only, without acquiring pixels.
        if unsafe { CGMainDisplayID() } == 0 {
            return Err(Status::Unsupported);
        }
        let filter = SCContentFilter::create()
            .with_window(self.selection.window)
            .build()
            .map_err(|_| Status::Unsupported)?;
        let config = SCStreamConfiguration::new()
            .with_width(s.width)
            .with_height(s.height)
            .with_shows_cursor(false)
            .with_captures_audio(false)
            .with_ignores_shadows_single_window(true)
            .and_then(|c| c.with_includes_child_windows(false))
            .map_err(|_| Status::Unsupported)?;
        self.authorization(s)?;
        self.capture_authorized(s)?;
        let image = async_io::block_on(futures_lite::future::or(
            async {
                async_io::Timer::at(self.deadline).await;
                Err(Status::TimedOut)
            },
            async {
                AsyncSCScreenshotManager::capture_image(&filter, &config)
                    .await
                    .map_err(|_| Status::Unverified)
            },
        ))?;
        self.authorization(s)?;
        self.capture_authorized(s)?;
        if image.width() != s.width as usize || image.height() != s.height as usize {
            return Err(Status::StaleSnapshot);
        }
        let bytes = image.rgba_data().map_err(|_| Status::Unverified)?;
        if bytes.len() != image.width() * image.height() * 4 {
            return Err(Status::Unverified);
        }
        let grayscale = bytes
            .chunks_exact(4)
            .map(|p| {
                ((77 * u32::from(p[0]) + 150 * u32::from(p[1]) + 29 * u32::from(p[2])) >> 8) as u8
            })
            .collect();
        Ok(Pixels {
            scope: s.clone(),
            grayscale,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_core::session::Target;
    #[test]
    fn exact_guest_window_generation_and_dimensions() {
        for scale in [1u8, 2] {
            let s = Scope {
                target: Target {
                    app: "octo.guest.7".into(),
                    window: "octo.Settings".into(),
                },
                generation: 1,
                width: 320 * u32::from(scale),
                height: 160 * u32::from(scale),
                scale,
            };
            let check = |actual, pid, id, size| verify(&s, actual, pid, 52, id, size);
            let size = [320., 160.];
            assert_eq!(check(&s, 7, 52, size), Ok(()));
            assert_eq!(check(&s, 7, 53, size), Err(Status::TargetChanged));
            assert_eq!(check(&s, 8, 52, size), Err(Status::TargetChanged));
            assert_eq!(check(&s, 7, 52, [300., 160.]), Err(Status::StaleSnapshot));
            let replacement = Scope {
                generation: 2,
                ..s.clone()
            };
            assert_eq!(check(&replacement, 7, 52, size), Err(Status::StaleSnapshot));
        }
    }
}
