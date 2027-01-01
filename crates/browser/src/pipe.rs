//! Private DevTools pipe for one disposable local fixture. No existing browser,
//! listener, executable, data directory or URL can be supplied by the caller.
use command_fds::{CommandFdExt, FdMapping};
use octo_core::session::Status;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use tempfile::TempDir;

#[cfg(target_os = "macos")]
const BINARY: &str = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
#[cfg(target_os = "linux")]
const BINARY: &str = "/usr/bin/chromium";

pub(crate) struct Pipe {
    child: Child,
    _profile: TempDir,
    input: io::PipeWriter,
    replies: Receiver<Value>,
    sequence: u64,
    session: Option<String>,
}
impl Pipe {
    #[cfg(test)]
    pub(crate) fn profile(&self) -> std::path::PathBuf {
        self._profile.path().to_owned()
    }
    pub(crate) fn start() -> io::Result<Self> {
        let profile = tempfile::Builder::new()
            .prefix("octo-isolated-")
            .tempdir()?;
        let (requests, input) = io::pipe()?;
        let (output, responses) = io::pipe()?;
        let child = Command::new(BINARY)
            .args([
                "--headless=new",
                "--remote-debugging-pipe",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-sync",
                "--disable-component-update",
                "--disable-extensions",
                "--disable-default-apps",
                "--use-mock-keychain",
                "--password-store=basic",
                "--host-resolver-rules=MAP * ~NOTFOUND",
                "--no-startup-window",
            ])
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            // The explicit browser test shows why a launch failed. The library stays silent.
            .stderr(if cfg!(test) {
                Stdio::inherit()
            } else {
                Stdio::null()
            })
            .fd_mappings(vec![
                FdMapping {
                    parent_fd: requests.into(),
                    child_fd: 3,
                },
                FdMapping {
                    parent_fd: responses.into(),
                    child_fd: 4,
                },
            ])
            .map_err(io::Error::other)?
            .spawn()?;
        let (tx, replies) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            let mut stream = BufReader::new(output);
            let mut bytes = Vec::new();
            loop {
                bytes.clear();
                if (&mut stream)
                    .take(262144)
                    .read_until(0, &mut bytes)
                    .is_err()
                    || bytes.pop() != Some(0)
                {
                    break;
                }
                let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                    break;
                };
                if value.get("id").is_some() && tx.send(value).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            _profile: profile,
            input,
            replies,
            sequence: 0,
            session: None,
        })
    }
    fn call(&mut self, method: &str, params: Value, d: Instant) -> Result<Value, Status> {
        if Instant::now() >= d {
            return Err(Status::TimedOut);
        }
        self.sequence += 1;
        let mut msg = json!({"id":self.sequence,"method":method,"params":params});
        if let Some(s) = &self.session {
            msg["sessionId"] = json!(s)
        }
        let mut bytes = msg.to_string().into_bytes();
        bytes.push(0);
        self.input
            .write_all(&bytes)
            .map_err(|_| Status::Unverified)?;
        let reply = self
            .replies
            .recv_timeout(d.saturating_duration_since(Instant::now()))
            .map_err(|_| Status::TimedOut)?;
        if reply["id"] != self.sequence
            || reply.get("sessionId").and_then(Value::as_str) != self.session.as_deref()
        {
            return Err(Status::TargetChanged);
        }
        reply.get("result").cloned().ok_or(Status::Unsupported)
    }
    pub(crate) fn setup(&mut self, d: Instant) -> Result<String, Status> {
        let context = self.call(
            "Target.createBrowserContext",
            json!({"disposeOnDetach":true}),
            d,
        )?;
        let id = context["browserContextId"]
            .as_str()
            .ok_or(Status::Unsupported)?;
        let tab = self.call(
            "Target.createTarget",
            json!({"url":"about:blank","browserContextId":id}),
            d,
        )?;
        let target = tab["targetId"].as_str().ok_or(Status::Unsupported)?;
        let attached = self.call(
            "Target.attachToTarget",
            json!({"targetId":target,"flatten":true}),
            d,
        )?;
        self.session = Some(
            attached["sessionId"]
                .as_str()
                .ok_or(Status::Unsupported)?
                .to_string(),
        );
        let tree = self.call("Page.getFrameTree", json!({}), d)?;
        self.call(
            "Page.setDocumentContent",
            json!({"frameId":tree["frameTree"]["frame"]["id"],"html":include_str!("fixture.html")}),
            d,
        )?;
        Ok(target.to_string())
    }
    pub(crate) fn evaluate(&mut self, expression: &str, d: Instant) -> Result<Value, Status> {
        let reply = self.call(
            "Runtime.evaluate",
            json!({"expression":expression,"returnByValue":true}),
            d,
        )?;
        if reply.get("exceptionDetails").is_some() {
            return Err(Status::Unverified);
        }
        reply["result"]
            .get("value")
            .cloned()
            .ok_or(Status::Unverified)
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        self.session = None;
        let _ = self.call(
            "Browser.close",
            json!({}),
            Instant::now() + Duration::from_millis(300),
        );
        for _ in 0..50 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
