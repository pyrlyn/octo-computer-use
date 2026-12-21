//! Host-provided AT-SPI proxies for the exact synthetic window and its
//! direct child. The host supplies uncached proxies and watches their lifetime.
use super::*;
use ashpd::desktop::{Session as Portal, SessionPortal};
use atspi_proxies::{accessible::AccessibleProxy, common::State, proxy_ext::ProxyExt};
use futures_util::StreamExt;
use std::{future::Future, time::Instant};

struct Close(Grant);
impl Drop for Close {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Invalidate local authority synchronously. A portal need not echo a
/// Closed signal when the client itself closes a session. Even cancellation
/// before the first poll of the returned future must leave the grant closed.
pub fn close_portal<'a, T: SessionPortal>(
    portal: &'a Portal<T>,
    grant: &Grant,
) -> impl Future<Output = Result<(), Status>> + 'a {
    grant.close();
    async move { portal.close().await.map_err(|_| Status::Unverified) }
}

/// Subscribe before exposing the grant. Run the returned future concurrently.
/// EOF, subscription failure and dropping the watcher also revoke the grant.
/// For a client-initiated close use [close_portal] with this same pair.
pub async fn subscribe<T: SessionPortal>(
    portal: &Portal<T>,
    grant: Grant,
) -> Result<impl Future<Output = ()> + '_, Status> {
    let receipt = subscribe_with_receipt(portal, grant).await?;
    Ok(async move {
        let _ = receipt.await;
    })
}

/// As [subscribe], but only a real Session.Closed signal yields Ok.
/// A disconnected bus still revokes access and cannot attest a desktop stop.
pub async fn subscribe_with_receipt<T: SessionPortal>(
    portal: &Portal<T>,
    grant: Grant,
) -> Result<impl Future<Output = Result<(), Status>> + '_, Status> {
    let guard = Close(grant);
    let closed = portal
        .receive_closed()
        .await
        .map_err(|_| Status::PermissionRequired)?;
    Ok(watch_closed(guard, closed))
}

fn watch_closed(
    guard: Close,
    closed: impl futures_util::Stream,
) -> impl Future<Output = Result<(), Status>> {
    guard.0.watching.store(true, Ordering::Release);
    async move {
        futures_util::pin_mut!(closed);
        let signal = closed.next().await;
        drop(guard);
        signal.map(|_| ()).ok_or(Status::Unverified)
    }
}

pub struct AtSpi {
    grant: Grant,
    window: AccessibleProxy<'static>,
    control: AccessibleProxy<'static>,
}

fn bounded<T>(
    deadline: Instant,
    task: impl Future<Output = Result<T, Status>>,
) -> Result<T, Status> {
    if Instant::now() >= deadline {
        return Err(Status::TimedOut);
    }
    async_io::block_on(futures_lite::future::or(
        async {
            async_io::Timer::at(deadline).await;
            Err(Status::TimedOut)
        },
        task,
    ))
}

impl AtSpi {
    /// Use the unique bus name and exact object paths. Do not search by label.
    pub fn bind(
        grant: Grant,
        window: AccessibleProxy<'static>,
        control: AccessibleProxy<'static>,
        policy: Policy,
    ) -> Result<Session<Self>, Status> {
        policy.permitted(false)?;
        let t = &grant.target;
        grant.check(t)?;
        if !t.app.starts_with(':')
            || window.inner().destination().as_str() != t.app
            || control.inner().destination().as_str() != t.app
            || window.inner().path().as_str() != t.window
        {
            return Err(Status::TargetChanged);
        }
        // Do not construct a second live engine for a sibling's control.
        // Its eventual Drop would also revoke the approved session.
        let adapter = Self {
            grant: grant.clone(),
            window,
            control,
        };
        bounded(
            Instant::now() + std::time::Duration::from_secs(2),
            adapter.check_parent(),
        )?;
        Ok(grant.session(adapter, policy))
    }

    async fn check_parent(&self) -> Result<(), Status> {
        let target = &self.grant.target;
        self.grant.check(target)?;
        let parent = self
            .control
            .parent()
            .await
            .map_err(|_| Status::TargetChanged)?;
        if parent.name_as_str() != Some(target.app.as_str())
            || parent.path_as_str() != target.window
        {
            return Err(Status::TargetChanged);
        }
        self.grant.check(target)
    }

    async fn read_state(&self) -> Result<Reading, Status> {
        let target = self.grant.target.clone();
        self.check_parent().await?;
        if !self
            .window
            .get_state()
            .await
            .map_err(|_| Status::TargetChanged)?
            .contains(State::Active)
        {
            return Err(Status::FocusLost);
        }
        let state = self
            .control
            .get_state()
            .await
            .map_err(|_| Status::TargetChanged)?;
        if !state.contains(State::Enabled) || !state.contains(State::Showing) {
            return Err(Status::PermissionRequired);
        }
        let text = self
            .control
            .proxies()
            .await
            .map_err(|_| Status::Unsupported)?
            .text()
            .await
            .map_err(|_| Status::Unsupported)?;
        let len = text
            .character_count()
            .await
            .map_err(|_| Status::Unsupported)?;
        if !(2..=3).contains(&len) {
            return Err(Status::Unsupported);
        }
        self.grant.check(&target)?;
        let checked = checked_text(
            &text
                .get_text(0, len)
                .await
                .map_err(|_| Status::Unsupported)?,
        )?;
        self.grant.check(&target)?;
        Ok(Reading {
            target,
            element_id: self.control.inner().path().to_string(),
            checked,
            focused: true,
            revision: 1,
        })
    }
}
impl Adapter for AtSpi {
    fn read(&mut self, d: Instant) -> Result<Reading, Status> {
        bounded(d, self.read_state())
    }
    fn toggle(&mut self, r: &Reading, d: Instant) -> Dispatch {
        let prepared = bounded(d, async {
            let action = self
                .control
                .proxies()
                .await
                .map_err(|_| Status::Unsupported)?
                .action()
                .await
                .map_err(|_| Status::Unsupported)?;
            if action.n_actions().await.map_err(|_| Status::Unsupported)? != 1
                || action.get_name(0).await.map_err(|_| Status::Unsupported)? != "toggle"
            {
                return Err(Status::Unsupported);
            }
            if &self.read_state().await? != r {
                return Err(Status::StaleSnapshot);
            }
            Ok(action)
        });
        let action = match prepared {
            Ok(a) => a,
            Err(s) => return Dispatch::Rejected(s),
        };
        if let Err(s) = self.grant.check(&r.target) {
            return Dispatch::Rejected(s);
        }
        match bounded(d, async {
            action.do_action(0).await.map_err(|_| Status::Unverified)
        }) {
            Ok(true) => Dispatch::Sent,
            Ok(false) => Dispatch::Rejected(Status::Unsupported),
            Err(s) => Dispatch::Uncertain(s),
        }
    }
    fn close(&mut self) {
        self.grant.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::stream;
    use octo_core::fixture::target;

    #[test]
    fn only_a_signal_confirms_closure_but_all_paths_revoke() {
        let fresh = || Grant::approved(target(), Desktop::GnomeWayland, Decision::Allow).unwrap();
        for (events, expected) in [(Some(()), Ok(())), (None, Err(Status::Unverified))] {
            let grant = fresh();
            let watcher = watch_closed(Close(grant.clone()), stream::iter(events));
            assert_eq!(grant.check(&target()), Ok(()));
            assert_eq!(async_io::block_on(watcher), expected);
            assert_eq!(grant.check(&target()), Err(Status::PermissionRequired));
        }
        let grant = fresh();
        let watcher = watch_closed(Close(grant.clone()), stream::pending::<()>());
        assert_eq!(grant.check(&target()), Ok(()));
        drop(watcher);
        assert_eq!(grant.check(&target()), Err(Status::PermissionRequired));
    }
}
