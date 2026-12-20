//! Confine each UIA provider to its own apartment. Never queue a second
//! dispatch after a timeout. A stalled provider cannot hold up another target.
use octo_core::session::*;
use std::{
    sync::mpsc::{self, SyncSender},
    time::Instant,
};

enum Job {
    Read(Instant, SyncSender<Result<Reading, Status>>),
    Toggle(Instant, Reading, SyncSender<Dispatch>),
}
enum Input {
    Ready,
    Verifying(Reading),
    Uncertain,
}
pub struct Worker {
    send: Option<SyncSender<Job>>,
    input: Input,
}
impl Worker {
    pub fn start<A: Adapter + 'static>(
        create: impl FnOnce() -> Result<A, Status> + Send + 'static,
    ) -> Self {
        let (send, recv) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut adapter = create();
            while let Ok(job) = recv.recv() {
                match job {
                    Job::Read(d, reply) => {
                        let _ = reply.send(match adapter.as_mut() {
                            Ok(a) if Instant::now() < d => a.read(d),
                            Ok(_) => Err(Status::TimedOut),
                            Err(s) => Err(*s),
                        });
                    }
                    Job::Toggle(d, r, reply) => {
                        let _ = reply.send(match adapter.as_mut() {
                            Ok(a) if Instant::now() < d => a.toggle(&r, d),
                            Ok(_) => Dispatch::Rejected(Status::TimedOut),
                            Err(s) => Dispatch::Rejected(*s),
                        });
                    }
                }
            }
            if let Ok(mut a) = adapter {
                a.close();
            }
        });
        Self {
            send: Some(send),
            input: Input::Ready,
        }
    }
}
impl Adapter for Worker {
    fn close(&mut self) {
        self.send.take();
    }
    fn read(&mut self, d: Instant) -> Result<Reading, Status> {
        let (tx, rx) = mpsc::sync_channel(1);
        let result = self
            .send
            .as_ref()
            .ok_or(Status::Cancelled)?
            .try_send(Job::Read(d, tx))
            .map_err(|_| Status::TimedOut)
            .and_then(|_| {
                rx.recv_timeout(d.saturating_duration_since(Instant::now()))
                    .map_err(|_| Status::TimedOut)?
            });
        // This is the engine's independent read after the provider reported success.
        if let Input::Verifying(before) = &self.input {
            let verified = result.as_ref().map_err(|s| *s).and_then(|current| {
                if Instant::now() >= d {
                    return Err(Status::TimedOut);
                }
                changed(before, current, true)?
                    .then_some(())
                    .ok_or(Status::Unverified)
            });
            self.input = if verified.is_ok() {
                Input::Ready
            } else {
                Input::Uncertain
            };
            verified?;
        }
        result
    }
    fn toggle(&mut self, r: &Reading, d: Instant) -> Dispatch {
        if !matches!(self.input, Input::Ready) {
            return Dispatch::Rejected(Status::Unverified);
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let Some(sender) = &self.send else {
            return Dispatch::Rejected(Status::Cancelled);
        };
        if sender.try_send(Job::Toggle(d, r.clone(), tx)).is_err() {
            return Dispatch::Rejected(Status::TimedOut);
        }
        let result = rx
            .recv_timeout(d.saturating_duration_since(Instant::now()))
            .unwrap_or(Dispatch::Uncertain(Status::TimedOut));
        self.input = match result {
            Dispatch::Sent => Input::Verifying(r.clone()),
            Dispatch::Uncertain(_) => Input::Uncertain,
            Dispatch::Rejected(_) => Input::Ready,
        };
        result
    }
}
#[cfg(windows)]
pub mod native;

pub fn validate(before: &Reading, current: &Reading, enabled: bool) -> Result<(), Status> {
    if changed(before, current, enabled)? {
        return Err(Status::StaleSnapshot);
    }
    Ok(())
}

fn changed(before: &Reading, current: &Reading, enabled: bool) -> Result<bool, Status> {
    if before.target != current.target || before.element_id != current.element_id {
        return Err(Status::TargetChanged);
    }
    if !current.focused {
        return Err(Status::FocusLost);
    }
    if !enabled {
        return Err(Status::PermissionRequired);
    }
    if before.revision != current.revision {
        return Err(Status::StaleSnapshot);
    }
    Ok(before.checked != current.checked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_core::fixture::Lab;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };
    struct Slow {
        calls: Arc<AtomicUsize>,
        release: mpsc::Receiver<()>,
    }
    impl Adapter for Slow {
        fn read(&mut self, _: Instant) -> Result<Reading, Status> {
            Ok(Lab::default().state)
        }
        fn toggle(&mut self, _: &Reading, _: Instant) -> Dispatch {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let _ = self.release.recv_timeout(Duration::from_secs(3));
            Dispatch::Sent
        }
    }
    #[test]
    fn timed_out_input_is_never_sent_again() {
        let calls = Arc::new(AtomicUsize::new(0));
        let (tx, release) = mpsc::channel();
        let counter = calls.clone();
        let mut a = Worker::start(move || {
            Ok(Slow {
                calls: counter,
                release,
            })
        });
        let d = || Instant::now() + Duration::from_secs(1);
        let r = a.read(d()).unwrap();
        assert!(matches!(
            a.toggle(&r, Instant::now() + Duration::from_millis(100)),
            Dispatch::Uncertain(Status::TimedOut)
        ));
        let mut other = Worker::start(|| Ok(octo_core::fixture::Fixture::default()));
        assert!(other.read(d()).is_ok());
        tx.send(()).unwrap();
        assert!(a.read(d()).is_ok());
        assert!(matches!(
            a.toggle(&r, d()),
            Dispatch::Rejected(Status::Unverified)
        ));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
    #[test]
    fn changed_value_cannot_hide_dpi_change_or_disabled_control() {
        let before = Lab::default().state;
        let mut after = before.clone();
        after.checked = !before.checked;
        assert_eq!(changed(&before, &after, true), Ok(true));
        assert_eq!(
            changed(&before, &after, false),
            Err(Status::PermissionRequired)
        );
        after.revision += 1;
        assert_eq!(changed(&before, &after, true), Err(Status::StaleSnapshot));
    }

    #[test]
    fn failed_final_verification_blocks_more_input_even_after_observing_again() {
        let mut worker = Worker::start(|| Ok(octo_core::fixture::Fixture::default()));
        let d = || Instant::now() + Duration::from_secs(1);
        let before = worker.read(d()).unwrap();
        assert!(matches!(worker.toggle(&before, d()), Dispatch::Sent));
        // The synthetic adapter increments its revision when it toggles.
        assert_eq!(worker.read(d()), Err(Status::StaleSnapshot));
        let current = worker.read(d()).unwrap();
        assert!(current.checked);
        assert!(matches!(
            worker.toggle(&current, d()),
            Dispatch::Rejected(Status::Unverified)
        ));
    }

    #[test]
    fn changed_dpi_and_disabled_control_reject_before_toggle() {
        let r = Lab::default().state;
        assert_eq!(
            validate(
                &r,
                &Reading {
                    revision: 144,
                    ..r.clone()
                },
                true
            ),
            Err(Status::StaleSnapshot)
        );
        assert_eq!(validate(&r, &r, false), Err(Status::PermissionRequired));
    }
}
