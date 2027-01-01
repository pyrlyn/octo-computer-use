//! Every version 1 operation returns the same result and error through the Rust API, the C ABI
//! that the CLI calls, and the MCP server.
use octo_core::fixture::Runtime;
use octo_ffi as _; // links the exported C functions
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char, c_void},
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

// The declarations of octo.h.
unsafe extern "C" {
    fn octo_fixture_new_v1(abi: u32, option: *const c_char) -> *mut c_void;
    fn octo_fixture_call_v1(handle: *mut c_void, bytes: *const u8, len: usize) -> *const c_char;
    fn octo_fixture_free_v1(handle: *mut c_void);
}

trait Transport {
    fn call(&mut self, envelope: &Value) -> Value;
}

impl Transport for Runtime {
    fn call(&mut self, envelope: &Value) -> Value {
        serde_json::from_str(&Runtime::call(self, envelope.to_string().as_bytes())).unwrap()
    }
}

struct Abi(*mut c_void);
impl Abi {
    fn start(option: &str) -> Self {
        let option = CString::new(option).unwrap();
        // SAFETY: a terminated string that outlives the call.
        let handle = unsafe { octo_fixture_new_v1(octo_core::ABI_VERSION, option.as_ptr()) };
        assert!(!handle.is_null());
        Self(handle)
    }
}
impl Transport for Abi {
    fn call(&mut self, envelope: &Value) -> Value {
        let bytes = envelope.to_string();
        // SAFETY: the live handle is used by one thread; the reply is read before the next call.
        let reply = unsafe {
            let reply = octo_fixture_call_v1(self.0, bytes.as_ptr(), bytes.len());
            assert!(!reply.is_null());
            CStr::from_ptr(reply)
        };
        serde_json::from_slice(reply.to_bytes()).unwrap()
    }
}
impl Drop for Abi {
    fn drop(&mut self) {
        // SAFETY: the handle is live and freed once.
        unsafe { octo_fixture_free_v1(self.0) }
    }
}

struct Mcp {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Mcp {
    fn start(option: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_octo-mcp"))
            .arg(option)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut server = Self {
            child,
            input,
            output,
        };
        server.rpc(
            "initialize",
            json!({"protocolVersion":"2025-11-25","capabilities":{},
                "clientInfo":{"name":"parity","version":"0"}}),
        );
        writeln!(
            server.input,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        server
    }
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        let message = json!({"jsonrpc":"2.0","id":1,"method":method,"params":params});
        writeln!(self.input, "{message}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let mut reply: Value = serde_json::from_str(&line).unwrap();
        reply["result"].take()
    }
}
impl Transport for Mcp {
    fn call(&mut self, envelope: &Value) -> Value {
        let mut result = self.rpc(
            "tools/call",
            json!({"name":"octo_session","arguments":envelope}),
        );
        let reply = result["structuredContent"].take();
        let text = result["content"][0]["text"].as_str().unwrap();
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), reply);
        assert_eq!(result["isError"], reply["status"] != "ok");
        reply
    }
}
impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Session IDs are random. Requests and compared replies use this name instead.
const SESSION: &str = "SESSION";

fn replies(transport: &mut dyn Transport, requests: &[Value]) -> Vec<Value> {
    let rename = |value: &Value, from: &str, to: &str| -> Value {
        serde_json::from_str(&value.to_string().replace(from, to)).unwrap()
    };
    let mut session = SESSION.to_string();
    requests
        .iter()
        .map(|request| {
            let reply = transport.call(&json!({
                "version":1,"request":rename(request, SESSION, &session)
            }));
            if let Some(id) = reply["session_id"].as_str() {
                session = id.into();
            }
            rename(&reply, &session, SESSION)
        })
        .collect()
}

fn open() -> Value {
    json!({"op":"open","target":{"app":"octo.fixture","window":"settings"}})
}
fn observe() -> Value {
    json!({"op":"observe","session_id":SESSION})
}
fn act(request: &str, snapshot: u32) -> Value {
    json!({"op":"act","session_id":SESSION,"request_id":request,
        "snapshot_id":format!("{SESSION}-{snapshot}"),"element_id":"notifications"})
}
fn close() -> Value {
    json!({"op":"close","session_id":SESSION})
}
fn with(mut request: Value, key: &str, value: Value) -> Value {
    request[key] = value;
    request
}
fn view(snapshot: u32, checked: bool) -> Value {
    json!({"status":"ok","observation":{"snapshot_id":format!("{SESSION}-{snapshot}"),
        "element_id":"notifications","checked":checked}})
}
fn status(status: &str) -> Value {
    json!({"status":status})
}
fn receipt(request: &str, status: &str, outcome: &str) -> Value {
    json!({"status":status,"request_id":request,"outcome":outcome})
}

fn check(scenario: &str, exchange: Vec<(Value, Value)>) {
    let option = format!("--fixture={scenario}");
    let (requests, expected): (Vec<_>, Vec<_>) = exchange.into_iter().unzip();
    let mut transports: [(&str, Box<dyn Transport>); 3] = [
        ("api", Box::new(Runtime::start(&option).unwrap())),
        ("abi", Box::new(Abi::start(&option))),
        ("mcp", Box::new(Mcp::start(&option))),
    ];
    for (name, transport) in &mut transports {
        let actual = replies(transport.as_mut(), &requests);
        for ((request, expected), actual) in requests.iter().zip(&expected).zip(&actual) {
            assert_eq!(actual, expected, "{name} {scenario}: {request}");
        }
    }
}

#[test]
fn approved_session_has_the_same_results_and_errors() {
    let opened = json!({"status":"ok","session_id":SESSION});
    let applied = with(
        with(view(3, true), "request_id", json!("r3")),
        "outcome",
        json!("applied"),
    );
    let other = json!({"app":"octo.fixture","window":"other"});
    check(
        "approved",
        vec![
            (with(open(), "target", other), status("target_changed")),
            (open(), opened),
            (open(), status("request_conflict")),
            (
                with(observe(), "session_id", json!("unknown")),
                status("session_expired"),
            ),
            (observe(), view(1, false)),
            (
                with(act("r1", 1), "element_id", json!("other")),
                receipt("r1", "unsupported", "not_applied"),
            ),
            // The rejected action consumed the observation.
            (act("r2", 1), receipt("r2", "stale_snapshot", "not_applied")),
            (observe(), view(2, false)),
            (act("r3", 2), applied.clone()),
            (act("r3", 2), applied),
            (
                act("r3", 3),
                receipt("r3", "request_conflict", "not_applied"),
            ),
            (act("", 3), status("invalid_request")),
            (
                json!({"op":"oracle"}),
                json!({"status":"ok","inputs":1,"checked":true}),
            ),
            (close(), status("ok")),
            // A closed session ends the grant of this engine.
            (open(), status("denied")),
            (observe(), status("denied")),
            (close(), status("denied")),
            (act("r4", 3), receipt("r4", "denied", "not_applied")),
        ],
    );
}

#[test]
fn unimplemented_operations_are_refused_everywhere() {
    let request = |op: &str| json!({"op":op,"session_id":SESSION});
    check(
        "approved",
        [
            "list_targets",
            "capabilities",
            "click",
            "scroll",
            "type",
            "key",
        ]
        .map(|op| (request(op), status("invalid_request")))
        .to_vec(),
    );
}

#[test]
fn refusals_and_uncertain_results_match() {
    let opened = || {
        vec![
            (open(), json!({"status":"ok","session_id":SESSION})),
            (observe(), view(1, false)),
        ]
    };
    for (scenario, result) in [("disabled", "disabled"), ("revoked", "denied")] {
        check(scenario, vec![(open(), status(result))]);
    }
    for (scenario, result, outcome) in [
        ("observe-only", "approval_required", "not_applied"),
        ("denied", "denied", "not_applied"),
        ("timeout", "timed_out", "unknown"),
    ] {
        let mut exchange = opened();
        exchange.push((act("r1", 1), receipt("r1", result, outcome)));
        exchange.push((observe(), view(2, outcome == "unknown")));
        check(scenario, exchange);
    }
    let mut exchange = opened();
    exchange[1].1 = status("permission_required");
    check("missing-permission", exchange);
}
