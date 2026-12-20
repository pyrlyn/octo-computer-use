use octo_capture::*;
use octo_core::{
    fixture::target,
    session::{Decision, Policy, Status},
};
use std::cell::Cell;

#[derive(Default)]
struct Counter {
    captured: Cell<bool>,
    semantic: bool,
    permission: bool,
    revoke: bool,
    replace: bool,
    uncertain: bool,
}
impl Window for Counter {
    fn authorization(&self, s: &Scope) -> Result<(), Status> {
        if s.target == target() {
            Ok(())
        } else {
            Err(Status::TargetChanged)
        }
    }
    fn accessibility(&self, _: &Scope) -> Result<Option<String>, Status> {
        Ok(self.semantic.then(|| "42".into()))
    }
    fn capture_authorized(&self, _: &Scope) -> Result<(), Status> {
        if self.permission && !(self.revoke && self.captured.get()) {
            Ok(())
        } else {
            Err(Status::PermissionRequired)
        }
    }
    fn frame(&self, s: &Scope) -> Result<Pixels, Status> {
        assert!(!self.captured.replace(true));
        let mut scope = s.clone();
        if self.replace {
            scope.generation += 1;
        }
        let mut grayscale = vec![];
        for row in ["#.#.###.", "#.#...#.", "###.###.", "..#.#...", "..#.###."] {
            for _ in 0..s.scale {
                for b in row.bytes() {
                    grayscale.extend(std::iter::repeat_n(
                        if b == b'#' { 0 } else { 255 },
                        s.scale.into(),
                    ));
                }
            }
        }
        if self.uncertain {
            grayscale[0] = 127;
        }
        Ok(Pixels { scope, grayscale })
    }
}
fn observe(c: &Counter, scale: u8, capture: Decision) -> Result<Evidence, Status> {
    let scope = Scope {
        target: target(),
        generation: 1,
        width: 8 * u32::from(scale),
        height: 5 * u32::from(scale),
        scale,
    };
    let policy = Policy {
        observe: Decision::Allow,
        enabled: true,
        ..Policy::default()
    };
    Observation {
        scope: &scope,
        policy: &policy,
        capture,
        ocr: true,
    }
    .read(c)
}
#[test]
fn local_fallback_with_distinct_sources() {
    for scale in [1, 2] {
        let c = Counter {
            permission: true,
            ..Counter::default()
        };
        assert!(matches!(observe(&c,scale,Decision::Allow),Ok(Evidence::LocalOcr(s)) if s=="42"));
    }
    let ax = Counter {
        semantic: true,
        ..Counter::default()
    };
    assert!(matches!(observe(&ax,1,Decision::Deny),Ok(Evidence::Accessibility(s)) if s=="42"));
    assert!(!ax.captured.get());
    let noisy = Counter {
        permission: true,
        uncertain: true,
        ..Counter::default()
    };
    assert!(matches!(
        observe(&noisy, 1, Decision::Allow),
        Ok(Evidence::Pixels(_))
    ));
}
#[test]
fn permission_is_separate_and_revocable() {
    let c = Counter::default();
    for (d, status) in [
        (Decision::Allow, Status::PermissionRequired),
        (Decision::Ask, Status::ApprovalRequired),
        (Decision::Deny, Status::Denied),
    ] {
        assert_eq!(observe(&c, 1, d).err(), Some(status));
        assert!(!c.captured.get());
    }
    let revoked = Counter {
        permission: true,
        revoke: true,
        ..Counter::default()
    };
    assert_eq!(
        observe(&revoked, 1, Decision::Allow).err(),
        Some(Status::PermissionRequired)
    );
    let replaced = Counter {
        permission: true,
        replace: true,
        ..Counter::default()
    };
    assert_eq!(
        observe(&replaced, 1, Decision::Allow).err(),
        Some(Status::StaleSnapshot)
    );
}

#[test]
fn counter_inside_a_window_requires_intact_bounded_cells() {
    for scale in [1, 2] {
        let k = usize::from(scale);
        let scope = Scope {
            target: target(),
            generation: 1,
            width: 12 * u32::from(scale),
            height: 8 * u32::from(scale),
            scale,
        };
        let mut window = Pixels {
            scope: scope.clone(),
            grayscale: vec![77; 96 * k * k],
        };
        let glyphs = Counter::default().frame(&scope).unwrap();
        for (y, line) in glyphs.grayscale.chunks_exact(8 * k).enumerate() {
            let start = (k + y) * 12 * k + 2 * k;
            window.grayscale[start..start + 8 * k].copy_from_slice(line);
        }
        assert!(matches!(window.counter([2,1],2), Some(Evidence::LocalOcr(v)) if v=="42"));
        for bad in [[u32::MAX, 1], [1, u32::MAX], [3, 1], [2, 4]] {
            assert!(window.counter(bad, 2).is_none());
        }
        assert!(window.counter([2, 1], 0).is_none());
        window.grayscale.pop();
        assert!(window.counter([2, 1], 2).is_none());
    }
}
