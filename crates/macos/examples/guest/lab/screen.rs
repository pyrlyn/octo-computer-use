use super::{Fixture, Report, Run, console, policy};
use octo_capture::{Evidence, Observation, Scope};
use octo_core::session::{Decision, Status, Target};
use octo_macos::{
    Frame,
    capture::{self, Selection},
};
use screencapturekit::{async_api::AsyncSCShareableContent, prelude::SCWindow};
use std::{cell::RefCell, time::Duration};

pub fn denial() {
    let fixture = Fixture::start();
    assert_eq!(capture::preflight(), Err(Status::PermissionRequired));
    fixture.verify(0);
    println!("PASS OS capture permission required before window lookup");
}

fn select(id: u32, pid: i32) -> SCWindow {
    capture::preflight().unwrap();
    let content = async_io::block_on(futures_lite::future::or(
        async {
            async_io::Timer::after(Duration::from_secs(2)).await;
            None
        },
        async {
            AsyncSCShareableContent::create()
                .with_exclude_desktop_windows(true)
                .with_on_screen_windows_only(true)
                .get()
                .await
                .ok()
        },
    ))
    .expect("bounded window lookup");
    content
        .windows()
        .into_iter()
        .find(|win| {
            win.window_id() == id
                && win
                    .owning_application()
                    .is_some_and(|app| app.process_id() == pid)
        })
        .expect("pinned child window")
}

struct Check<'a> {
    fixture: &'a Fixture,
    run: RefCell<Run>,
    scope: Scope,
    initial: Report,
    pid: i32,
    window: SCWindow,
}

impl<'a> Check<'a> {
    fn new(fixture: &'a Fixture) -> Self {
        let mut run = Run::open(fixture, Decision::Deny);
        assert!(!run.read().checked);
        let initial = fixture.report();
        let scale = initial.scale;
        assert!(matches!(scale, 1 | 2));
        let pid = fixture.child.borrow().id() as i32;
        let scope = Scope {
            target: Target {
                app: format!("octo.guest.{pid}"),
                window: "octo.Settings".into(),
            },
            generation: initial.generation,
            width: initial.points[0] * u32::from(scale),
            height: initial.points[1] * u32::from(scale),
            scale,
        };
        let window = select(initial.settings, pid);
        Self {
            fixture,
            run: RefCell::new(run),
            scope,
            initial,
            pid,
            window,
        }
    }

    fn live(&self) -> Result<Scope, Status> {
        if !console()
            || !self.fixture.authorized.get()
            || !matches!(self.fixture.child.borrow_mut().try_wait(), Ok(None))
        {
            return Err(Status::Denied);
        }
        let report = self.fixture.report();
        if !report.focused {
            return Err(Status::FocusLost);
        }
        if report.settings != self.initial.settings {
            return Err(Status::TargetChanged);
        }
        if report != self.initial {
            return Err(Status::StaleSnapshot);
        }
        Ok(self.scope.clone())
    }

    fn read(&self, id: u32, grant: Decision, counter: bool) -> Result<Evidence, Status> {
        let request = Observation {
            scope: &self.scope,
            policy: &policy(Decision::Deny),
            capture: grant,
            ocr: false,
        };
        let selection = Selection {
            window: &self.window,
            pid: self.pid,
            window_id: id,
            current_scope: &|| self.live(),
            read_ax: &|| {
                let state = self.run.borrow_mut().read();
                // Only the bitmap counter lacks an AX value in this fixed fixture.
                Ok((!counter).then(|| state.checked.to_string()))
            },
        };
        capture::observe(&request, selection)
    }

    fn verify(&self) {
        let id = self.initial.settings;
        assert!(
            matches!(self.read(id, Decision::Deny, false), Ok(Evidence::Accessibility(s)) if s=="false")
        );
        assert!(matches!(
            self.read(id, Decision::Deny, true),
            Err(Status::Denied)
        ));
        assert!(matches!(
            self.read(self.initial.other, Decision::Allow, true),
            Err(Status::TargetChanged)
        ));
        let Evidence::Pixels(pixels) = self.read(id, Decision::Allow, true).unwrap() else {
            panic!("expected a scoped frame")
        };
        let [width, height] = self.initial.points;
        let scale = pixels.scope.scale;
        println!(
            "frame {}x{} at {scale}x, backing {}x",
            pixels.scope.width, pixels.scope.height, self.initial.scale
        );
        let counter = pixels.counter([120, height - 29], 2);
        assert!(matches!(counter, Some(Evidence::LocalOcr(s)) if s == "42"));
        let frame = Frame {
            generation: self.scope.generation,
            points: [width, height],
            preview: [width / 2, height / 2],
            scale,
        };
        let point = frame.locate(frame, [30, (height - 66) / 2]).unwrap();
        assert_eq!(point, [60, height - 66]);
        self.fixture.send(&format!("hit {} {}", point[0], point[1]));
        assert_eq!(self.fixture.line(), "notifications");
        self.fixture.verify(0);
        println!("PASS {scale}x OCR 42, resized preview hit notifications, zero dispatch");
    }
}

pub fn acceptance() {
    let fixture = Fixture::start();
    let first = Check::new(&fixture);
    first.verify();
    fixture.send("resize");
    fixture.verify(0);
    assert!(matches!(
        first.read(first.initial.settings, Decision::Allow, true),
        Err(Status::StaleSnapshot)
    ));
    first.run.borrow_mut().engine.revoke();
    let second = Check::new(&fixture);
    assert_eq!(first.scope.scale, second.scope.scale);
    assert_ne!(first.scope.generation, second.scope.generation);
    second.verify();
    fixture.authorized.set(false);
    assert!(matches!(
        second.read(second.initial.settings, Decision::Allow, true),
        Err(Status::Denied)
    ));
    second.run.borrow_mut().engine.revoke();
    println!("PASS stale resize and withdrawn capture grant");
}
