//! The session that a transport serves when its host starts it with `--browser=...`.
use octo_core::session::*;
use std::time::Duration;

/// The page has one window for the client. The identity of the real tab stays in the adapter.
pub(crate) fn target() -> Target {
    Target {
        app: "octo.browser.fixture".into(),
        window: "settings".into(),
    }
}

/// Either a policy-checked engine over a page, or the reason why there is no page.
enum Session<A: Adapter> {
    Open(Box<Engine<A>>),
    Refused(Status),
}

impl<A: Adapter> Session<A> {
    /// Launches nothing unless the policy lets the client observe.
    fn start(policy: Policy, launch: impl FnOnce(&Policy) -> Result<A, Status>) -> Self {
        match policy.permitted(false).and_then(|()| launch(&policy)) {
            Ok(page) => Self::Open(Box::new(Engine::new(page, target(), policy))),
            Err(status) => Self::Refused(status),
        }
    }
}

impl<A: Adapter> Endpoint for Session<A> {
    fn target(&self) -> Target {
        target()
    }

    fn call(&mut self, bytes: &[u8]) -> String {
        let reply = match self {
            Self::Open(engine) => engine.execute_json(bytes),
            Self::Refused(status) => match serde_json::from_slice(bytes) {
                Ok(Envelope { version: 1, .. }) => Reply::new(*status),
                _ => Reply::new(Status::InvalidRequest),
            },
        };
        serde_json::to_string(&reply).expect("serializable receipt")
    }
}

/// The policy behind a host option. None for an option that is not one of these.
fn policy(option: &str) -> Option<Policy> {
    let input = match option {
        "--browser=disabled" | "--browser=denied" => Decision::Deny,
        "--browser=observe-only" => Decision::Ask,
        "--browser=approved" => Decision::Allow,
        _ => return None,
    };
    Some(Policy {
        enabled: option != "--browser=disabled",
        observe: Decision::Allow,
        input,
        denied: false,
        ttl: Duration::from_secs(60),
    })
}

/// Starts the bundled page in a disposable browser. Without a supported browser every request gets
/// `unsupported`; nothing falls back to another adapter. None for an unknown option.
pub fn start(option: &str) -> Option<Box<dyn Endpoint>> {
    let policy = policy(option)?;
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    return Some(Box::new(Session::start(policy, crate::Browser::launch)));
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    return Some(Box::new(Session::<octo_core::fixture::Fixture>::start(
        policy,
        |_| Err(Status::Unsupported),
    )));
}

#[cfg(test)]
mod tests {
    use super::*;
    use octo_core::fixture::Fixture;
    use serde_json::{Value, json};

    fn page() -> Fixture {
        let page = Fixture::default();
        page.0.borrow_mut().state.target = target();
        page
    }

    fn ask(session: &mut dyn Endpoint, request: Value) -> Value {
        let envelope = json!({"version":1,"request":request});
        serde_json::from_str(&session.call(envelope.to_string().as_bytes())).unwrap()
    }

    fn open(session: &mut dyn Endpoint) -> Value {
        let target = json!({"app":"octo.browser.fixture","window":"settings"});
        ask(session, json!({"op":"open","target":target}))
    }

    /// Opens, observes and toggles once. Returns the action receipt.
    fn toggle(session: &mut dyn Endpoint) -> Value {
        let id = open(session)["session_id"].clone();
        let view = ask(session, json!({"op":"observe","session_id":id}));
        assert_eq!(view["status"], "ok");
        ask(
            session,
            json!({"op":"act","session_id":id,"request_id":"once",
                "snapshot_id":view["observation"]["snapshot_id"],
                "element_id":view["observation"]["element_id"]}),
        )
    }

    #[test]
    fn the_host_option_decides_what_a_session_may_do() {
        for (option, status, inputs) in [
            ("--browser=approved", "ok", 1),
            ("--browser=observe-only", "approval_required", 0),
            ("--browser=denied", "denied", 0),
        ] {
            let page = page();
            let mut session = Session::start(policy(option).unwrap(), |_| Ok(page.clone()));
            assert_eq!(toggle(&mut session)["status"], status, "{option}");
            assert_eq!(page.0.borrow().inputs, inputs, "{option}");
        }
        assert!(policy("--browser").is_none());
        assert!(policy("--browser=https://example.com").is_none());
    }

    #[test]
    fn a_disabled_session_launches_nothing() {
        let launch = |_: &Policy| -> Result<Fixture, Status> { panic!("launched") };
        let mut session = Session::start(policy("--browser=disabled").unwrap(), launch);
        assert_eq!(open(&mut session), json!({"status":"disabled"}));
    }

    #[test]
    fn a_missing_browser_is_unsupported_and_never_another_adapter() {
        let launch = |_: &Policy| Err::<Fixture, _>(Status::Unsupported);
        let mut session = Session::start(policy("--browser=approved").unwrap(), launch);
        for request in [
            json!({"op":"open","target":{"app":"octo.fixture","window":"settings"}}),
            json!({"op":"observe","session_id":"any"}),
        ] {
            assert_eq!(ask(&mut session, request), json!({"status":"unsupported"}));
        }
        let invalid = ask(
            &mut session,
            json!({"op":"navigate","url":"https://example.com"}),
        );
        assert_eq!(invalid, json!({"status":"invalid_request"}));
    }

    #[test]
    fn only_the_bundled_page_can_be_opened() {
        let mut session = Session::start(policy("--browser=approved").unwrap(), |_| Ok(page()));
        let other = json!({"op":"open","target":{"app":"octo.fixture","window":"settings"}});
        assert_eq!(ask(&mut session, other)["status"], "target_changed");
        assert_eq!(open(&mut session)["status"], "ok");
    }
}
