//! Foreground-only guest prototype. No discovery through the production transports.
use octo_core::session::{Reading, Status};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
pub mod ax;
#[cfg(all(target_os = "macos", feature = "guest-capture"))]
pub mod capture;

/// Notifications only shorten the wait. Require an independent read of the
/// same focused window and control, including when the provider emits nothing.
pub fn await_change(
    before: &Reading,
    deadline: Instant,
    mut wait: impl FnMut(Duration),
    mut read: impl FnMut() -> Result<Reading, Status>,
) -> Result<(), Status> {
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Status::TimedOut);
        }
        wait(remaining.min(Duration::from_millis(25)));
        if Instant::now() >= deadline {
            return Err(Status::TimedOut);
        }
        let next = read()?;
        if Instant::now() >= deadline {
            return Err(Status::TimedOut);
        }
        if next.target != before.target || next.element_id != before.element_id {
            return Err(Status::TargetChanged);
        }
        if next.revision != before.revision {
            return Err(Status::StaleSnapshot);
        }
        if !next.focused {
            return Err(Status::FocusLost);
        }
        if next.checked != before.checked {
            return Ok(());
        }
    }
}

/// A resized preview pixel maps to a point inside this exact window, never
/// to a desktop coordinate. Revalidate the full geometry before using it.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Frame {
    pub generation: u64,
    pub points: [u32; 2],
    pub preview: [u32; 2],
    pub scale: u8,
}
impl Frame {
    pub fn locate(self, current: Self, at: [u32; 2]) -> Result<[u32; 2], Status> {
        if self != current {
            return Err(Status::StaleSnapshot);
        }
        if !matches!(self.scale, 1 | 2) {
            return Err(Status::Unsupported);
        }
        let mut result = [0; 2];
        for i in 0..2 {
            if at[i] >= self.preview[i] || self.points[i] == 0 {
                return Err(Status::InvalidRequest);
            }
            let pixels = self.points[i]
                .checked_mul(self.scale.into())
                .ok_or(Status::InvalidRequest)?;
            let raw = u64::from(at[i]) * u64::from(pixels) / u64::from(self.preview[i]);
            result[i] = (raw / u64::from(self.scale)) as u32;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_core::fixture::Lab;
    #[test]
    fn deadline_replacement_denial_and_lost_focus() {
        let r = Lab::default().state;
        let later = Instant::now() + Duration::from_secs(1);
        let mut count = 0;
        await_change(
            &r,
            later,
            |_| {},
            || {
                count += 1;
                Ok(Reading {
                    checked: count == 2,
                    ..r.clone()
                })
            },
        )
        .unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            await_change(&r, later, |_| {}, || Err(Status::PermissionRequired)),
            Err(Status::PermissionRequired)
        );
        assert_eq!(
            await_change(
                &r,
                later,
                |_| {},
                || Ok(Reading {
                    revision: r.revision + 1,
                    checked: !r.checked,
                    ..r.clone()
                })
            ),
            Err(Status::StaleSnapshot)
        );
        let mut other = r.clone();
        other.target.window = "reopened".into();
        assert_eq!(
            await_change(&r, later, |_| {}, || Ok(other.clone())),
            Err(Status::TargetChanged)
        );
        assert_eq!(
            await_change(
                &r,
                later,
                |_| {},
                || Ok(Reading {
                    focused: false,
                    ..r.clone()
                })
            ),
            Err(Status::FocusLost)
        );
        assert_eq!(
            await_change(
                &r,
                Instant::now() + Duration::from_millis(4),
                std::thread::sleep,
                || Ok(r.clone())
            ),
            Err(Status::TimedOut)
        );
    }
    #[test]
    fn resized_one_and_two_x() {
        for scale in [1, 2] {
            let f = Frame {
                generation: 2,
                points: [320, 160],
                preview: [120, 60],
                scale,
            };
            assert_eq!(f.locate(f, [45, 36]), Ok([120, 96]));
            assert_eq!(f.locate(f, [120, 0]), Err(Status::InvalidRequest));
            assert_eq!(
                f.locate(Frame { generation: 3, ..f }, [45, 36]),
                Err(Status::StaleSnapshot)
            );
            assert_eq!(
                f.locate(
                    Frame {
                        points: [400, 160],
                        ..f
                    },
                    [45, 36]
                ),
                Err(Status::StaleSnapshot)
            );
        }
    }
}
