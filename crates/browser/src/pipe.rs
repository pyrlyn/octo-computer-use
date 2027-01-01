//! Private DevTools pipe for one disposable local fixture. No existing browser,
//! listener, executable, data directory or URL can be supplied by the caller.
use command_fds::{CommandFdExt, FdMapping};
use octo_core::session::Status;
use serde_json::{Value, json};
use std::{
    io::{self, BufRead, BufReader, PipeReader, PipeWriter, Read, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};
use tempfile::TempDir;

#[cfg(target_os = "macos")]
const BINARY: &str = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
#[cfg(target_os = "linux")]
const BINARY: &str = "/usr/bin/chromium";

/// How long the browser may take to start and show the page. The first start after a boot reads
/// the whole browser from disk: on a hosted CI runner that alone took over 10 seconds.
pub(crate) const LAUNCH_LIMIT: Duration = Duration::from_secs(30);

/// Largest accepted message, including its NUL terminator.
const MAX_MESSAGE: u64 = 262_144;

/// Reads the next NUL-terminated message without the terminator. An oversized one is
/// consumed and dropped. None at the end of the stream or on an I/O error.
fn next_message(stream: &mut impl BufRead, bytes: &mut Vec<u8>) -> Option<()> {
    loop {
        bytes.clear();
        let read = stream
            .by_ref()
            .take(MAX_MESSAGE)
            .read_until(0, bytes)
            .ok()?;
        if bytes.pop()? == 0 {
            return Some(());
        }
        if (read as u64) < MAX_MESSAGE {
            return None;
        }
        stream.skip_until(0).ok()?;
    }
}

/// Matches replies to requests over the two ends of the DevTools pipe.
struct Channel {
    input: PipeWriter,
    replies: Receiver<Value>,
    sequence: u64,
    session: Option<String>,
}
impl Channel {
    fn new(input: PipeWriter, output: PipeReader) -> Self {
        let (tx, replies) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            let mut stream = BufReader::new(output);
            let mut bytes = Vec::new();
            while next_message(&mut stream, &mut bytes).is_some() {
                let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
                    break;
                };
                if value.get("id").is_some() && tx.send(value).is_err() {
                    break;
                }
            }
        });
        Self {
            input,
            replies,
            sequence: 0,
            session: None,
        }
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
        let reply = loop {
            let reply = self
                .replies
                .recv_timeout(d.saturating_duration_since(Instant::now()))
                .map_err(|e| match e {
                    RecvTimeoutError::Timeout => Status::TimedOut,
                    // The reader stopped, so no later call can succeed either.
                    RecvTimeoutError::Disconnected => Status::Unverified,
                })?;
            // A call that timed out may still be answered later. Its reply is not ours.
            if reply["id"].as_u64().is_none_or(|id| id >= self.sequence) {
                break reply;
            }
        };
        if reply["id"] != self.sequence
            || reply.get("sessionId").and_then(Value::as_str) != self.session.as_deref()
        {
            return Err(Status::TargetChanged);
        }
        reply.get("result").cloned().ok_or(Status::Unsupported)
    }
}

pub(crate) struct Pipe {
    child: Child,
    _profile: TempDir,
    channel: Channel,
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
        Ok(Self {
            child,
            _profile: profile,
            channel: Channel::new(input, output),
        })
    }
    fn call(&mut self, method: &str, params: Value, d: Instant) -> Result<Value, Status> {
        self.channel.call(method, params, d)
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
        self.channel.session = Some(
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
        self.channel.session = None;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A channel whose browser end is the given function. It gets one request at a time.
    fn channel(mut browser: impl FnMut(Value, &mut PipeWriter) + Send + 'static) -> Channel {
        let (requests, input) = io::pipe().unwrap();
        let (output, mut responses) = io::pipe().unwrap();
        std::thread::spawn(move || {
            for request in BufReader::new(requests).split(0) {
                browser(
                    serde_json::from_slice(&request.unwrap()).unwrap(),
                    &mut responses,
                );
            }
        });
        Channel::new(input, output)
    }
    fn send(output: &mut PipeWriter, message: Value) {
        let mut bytes = message.to_string().into_bytes();
        bytes.push(0);
        output.write_all(&bytes).unwrap();
    }
    fn call(channel: &mut Channel, limit: Duration) -> Result<Value, Status> {
        channel.call("Test.call", json!({}), Instant::now() + limit)
    }
    const LONG: Duration = Duration::from_secs(10);
    const SHORT: Duration = Duration::from_millis(50);

    #[test]
    fn late_reply_is_not_taken_for_the_next_call() {
        let mut pipe = channel(|request, output| {
            let id = request["id"].as_u64().unwrap();
            // The first call is answered only after the second one was sent.
            if id == 2 {
                send(output, json!({"id":1,"result":"late"}));
            }
            if id > 1 {
                send(output, json!({"id":id,"result":id}));
            }
        });
        assert_eq!(call(&mut pipe, SHORT), Err(Status::TimedOut));
        assert_eq!(call(&mut pipe, LONG), Ok(json!(2)));
        assert_eq!(call(&mut pipe, LONG), Ok(json!(3)));
    }

    #[test]
    fn oversized_messages_do_not_stop_later_calls() {
        let mut pipe = channel(|request, output| {
            let id = request["id"].as_u64().unwrap();
            let big = "x".repeat(MAX_MESSAGE as usize);
            match id {
                1 => send(output, json!({"method":"Test.event","params":big})),
                2 => return send(output, json!({"id":2,"result":big})),
                _ => {}
            }
            send(output, json!({"id":id,"result":id}));
        });
        assert_eq!(call(&mut pipe, LONG), Ok(json!(1)));
        assert_eq!(call(&mut pipe, SHORT), Err(Status::TimedOut));
        assert_eq!(call(&mut pipe, LONG), Ok(json!(3)));
    }

    #[test]
    fn message_limit_includes_the_terminator() {
        let limit = MAX_MESSAGE as usize;
        let mut stream = vec![b'a'; limit - 1];
        stream.push(0);
        stream.extend(vec![b'b'; limit]);
        stream.extend(b"\0c\0cut");
        let (mut stream, mut bytes) = (stream.as_slice(), Vec::new());
        assert_eq!(next_message(&mut stream, &mut bytes), Some(()));
        assert_eq!(bytes, vec![b'a'; limit - 1]);
        assert_eq!(next_message(&mut stream, &mut bytes), Some(()));
        assert_eq!(bytes, b"c");
        assert_eq!(next_message(&mut stream, &mut bytes), None);
    }

    #[test]
    fn ended_stream_is_not_a_timeout() {
        let mut pipe = channel(|_, output| drop(output.write_all(b"not json\0")));
        assert_eq!(call(&mut pipe, LONG), Err(Status::Unverified));
        assert_eq!(call(&mut pipe, LONG), Err(Status::Unverified));
    }
}
