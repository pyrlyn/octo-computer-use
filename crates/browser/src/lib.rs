//! Only the bundled synthetic page in an ephemeral headless browser.
#![forbid(unsafe_code)]
#![cfg(any(target_os = "macos", target_os = "linux"))]
mod pipe;
use octo_core::session::*;
use pipe::{LAUNCH_LIMIT, Pipe};
use serde_json::Value;
use std::{cell::RefCell, rc::Rc, time::Instant};

pub struct Browser {
    pipe: Rc<RefCell<Option<Pipe>>>,
    target: Target,
}

fn decode(target: &Target, v: Value) -> Result<Reading, Status> {
    Ok(Reading {
        target: target.clone(),
        revision: v["generation"].as_u64().ok_or(Status::TargetChanged)?,
        element_id: "checkbox:Notifications".into(),
        focused: true,
        checked: v["checked"].as_bool().ok_or(Status::TargetChanged)?,
    })
}

impl Browser {
    /// Start a new process and context only after explicit host opt-in.
    /// No connection to a user's existing profile is supported.
    pub fn isolated_fixture(policy: Policy) -> Result<(Engine<Self>, Target), Status> {
        let adapter = Self::launch(&policy)?;
        let target = adapter.target.clone();
        Ok((Engine::new(adapter, target.clone(), policy), target))
    }
    fn launch(policy: &Policy) -> Result<Self, Status> {
        policy.permitted(false)?;
        let mut pipe = Pipe::start().map_err(|_| Status::Unsupported)?;
        let tab = pipe.setup(Instant::now() + LAUNCH_LIMIT)?;
        Ok(Self {
            pipe: Rc::new(RefCell::new(Some(pipe))),
            target: Target {
                app: "octo.browser.fixture".into(),
                window: tab,
            },
        })
    }
}
impl Adapter for Browser {
    fn close(&mut self) {
        self.pipe.borrow_mut().take();
    }
    fn read(&mut self, d: Instant) -> Result<Reading, Status> {
        let state = self
            .pipe
            .borrow_mut()
            .as_mut()
            .ok_or(Status::Cancelled)?
            .evaluate("inspectFixture()", d)?;
        decode(&self.target, state)
    }
    fn toggle(&mut self, expected: &Reading, d: Instant) -> Dispatch {
        if expected.target != self.target {
            return Dispatch::Rejected(Status::TargetChanged);
        }
        if expected.element_id != "checkbox:Notifications" {
            return Dispatch::Rejected(Status::Unsupported);
        }
        let script = format!("toggleFixture({}, {})", expected.revision, expected.checked);
        let mut slot = self.pipe.borrow_mut();
        let Some(pipe) = slot.as_mut() else {
            return Dispatch::Rejected(Status::Cancelled);
        };
        match pipe.evaluate(&script, d) {
            Ok(Value::Bool(true)) => Dispatch::Sent,
            Ok(Value::Bool(false)) => Dispatch::Rejected(Status::StaleSnapshot),
            _ => Dispatch::Uncertain(Status::Unverified),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;
    #[test]
    fn disabled_before_launch_and_missing_semantic_control() {
        assert!(matches!(
            Browser::isolated_fixture(Policy::default()),
            Err(Status::Disabled)
        ));
        let t = octo_core::fixture::target();
        for v in [
            Value::Null,
            json!({"checked":false}),
            json!({"checked":1,"generation":1}),
        ] {
            assert_eq!(decode(&t, v), Err(Status::TargetChanged));
        }
    }
    #[test]
    #[ignore = "explicit isolated local browser test"]
    fn isolated_checkbox() {
        let p = Policy {
            enabled: true,
            observe: Decision::Allow,
            input: Decision::Allow,
            ttl: Duration::from_secs(30),
            ..Policy::default()
        };
        let browser = Browser::launch(&p).expect("launch disposable browser");
        let oracle = browser.pipe.clone();
        let profile = oracle.borrow().as_ref().unwrap().profile();
        assert!(profile.is_dir());
        let eval = |script: &str| {
            oracle
                .borrow_mut()
                .as_mut()
                .unwrap()
                .evaluate(script, Instant::now() + Duration::from_secs(2))
                .unwrap()
        };
        let target = browser.target.clone();
        let mut engine = Engine::new(browser, target.clone(), p);
        let other = Target {
            window: "other-tab".into(),
            ..target.clone()
        };
        assert_eq!(
            engine.execute(Request::Open { target: other }).status,
            Status::TargetChanged
        );
        let id = engine.execute(Request::Open { target }).session_id.unwrap();
        let observe = || Request::Observe {
            session_id: id.clone(),
        };
        let act = |view: Observation, key: &str| Request::Act {
            session_id: id.clone(),
            request_id: key.into(),
            snapshot_id: view.snapshot_id,
            element_id: view.element_id,
        };
        let first = engine
            .execute(observe())
            .observation
            .expect("initial checkbox");
        assert!(!first.checked);
        assert_eq!(eval("[inputs,output.textContent]"), json!([0, "off"]));
        eval(
            "(()=>{const modal=document.createElement('dialog');document.body.append(modal);modal.showModal();modal.close();modal.remove();return true})()",
        );
        assert_eq!(
            engine.execute(act(first, "old")).status,
            Status::StaleSnapshot
        );
        assert_eq!(eval("inputs"), 0);
        let fresh = engine.execute(observe()).observation.unwrap();
        let req = act(fresh, "once");
        let receipt = engine.execute(req.clone());
        assert_eq!(receipt.outcome, Some(Outcome::Applied));
        assert_eq!(receipt, engine.execute(req));
        assert!(receipt.observation.unwrap().checked);
        assert_eq!(eval("[inputs,output.textContent]"), json!([1, "on"]));
        let after = engine.execute(observe()).observation.unwrap();
        eval("box.replaceWith(box.cloneNode(true));true");
        assert_eq!(
            engine.execute(act(after, "replaced")).status,
            Status::TargetChanged
        );
        assert_eq!(eval("inputs"), 1);
        assert_eq!(
            engine.execute(Request::Close { session_id: id }).status,
            Status::Ok
        );
        assert!(oracle.borrow().is_none());
        assert!(!profile.exists());
    }
}
