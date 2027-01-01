#![forbid(unsafe_code)]

use octo_core::{fixture::Runtime, session::Endpoint};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const VERSION: &str = "2025-11-25";
const MAX_FRAME: u64 = 65_536;

#[derive(Default, PartialEq, Eq)]
enum Phase {
    #[default]
    New,
    Negotiated,
    Ready,
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[cfg(test)]
fn handle(msg: Value, phase: &mut Phase) -> Option<Value> {
    respond(msg, phase, None)
}

fn respond(msg: Value, phase: &mut Phase, session: Option<&mut dyn Endpoint>) -> Option<Value> {
    let id = msg.get("id").cloned().unwrap_or(Value::Null);
    if !(id.is_null() || id.is_i64() || id.is_u64() || id.is_string()) {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    }
    if msg["jsonrpc"] != "2.0" || !msg["method"].is_string() {
        return Some(error(id, -32600, "Invalid Request"));
    }
    let method = msg["method"].as_str()?;
    let valid_params = msg.get("params").is_none_or(Value::is_object);
    if msg.get("id").is_none() {
        if valid_params && *phase == Phase::Negotiated && method == "notifications/initialized" {
            *phase = Phase::Ready;
        }
        return None;
    }
    if id.is_null() {
        return Some(error(Value::Null, -32600, "Invalid Request"));
    }
    if !valid_params {
        return Some(error(id, -32602, "Expected named parameters"));
    }
    let payload = match method {
        "ping" => json!({}),
        "initialize" if *phase == Phase::New => {
            if !msg["params"]["protocolVersion"].is_string()
                || !msg["params"]["clientInfo"]["name"].is_string()
                || !msg["params"]["clientInfo"]["version"].is_string()
                || !msg["params"]["capabilities"].is_object()
            {
                return Some(error(id, -32602, "Invalid initialize parameters"));
            }
            *phase = Phase::Negotiated;
            json!({
                "protocolVersion":VERSION, "capabilities":{"tools":{}},
                "serverInfo":{"name":"octo","version":env!("CARGO_PKG_VERSION")}
            })
        }
        _ if *phase != Phase::Ready => return Some(error(id, -32000, "Not initialized")),
        "tools/list" => {
            let mut tools = vec![json!({
                "name":"octo_capabilities", "description":"Read the currently available Octo capabilities.",
                "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
                "annotations":{"readOnlyHint":true}
            })];
            if let Some(session) = session {
                let target = session.target();
                let ops = if target.app == "octo.fixture" {
                    json!(["open", "observe", "act", "close", "oracle"])
                } else {
                    json!(["open", "observe", "act", "close"])
                };
                tools.push(json!({
                    "name":"octo_session","description":format!(
                        "Synthetic fixture only. Open {}/{}, observe, toggle notifications once or close.",
                        target.app, target.window
                    ),
                    "inputSchema":{"type":"object","properties":{
                        "version":{"const":1},
                        "request":{"type":"object","properties":{
                            "op":{"enum":ops},
                            "target":{"type":"object","properties":{"app":{"const":target.app},"window":{"const":target.window}}},
                            "session_id":{"type":"string"},"snapshot_id":{"type":"string"},
                            "element_id":{"type":"string"},"request_id":{"type":"string"}
                        },"required":["op"],"additionalProperties":false}
                    },"required":["version","request"],"additionalProperties":false}
                }));
            }
            json!({"tools":tools})
        }
        "tools/call" if msg["params"]["name"] == "octo_session" && session.is_some() => {
            let args = &msg["params"]["arguments"];
            if !args.is_object() {
                return Some(error(id, -32602, "Expected session envelope"));
            }
            let text = session?.call(args.to_string().as_bytes());
            let result: Value = serde_json::from_str(&text).expect("fixture JSON");
            json!({"isError":result["status"]!="ok","structuredContent":result,"content":[{"type":"text","text":text}]})
        }
        "tools/call" => {
            let p = &msg["params"];
            if p["name"] != "octo_capabilities"
                || p.get("arguments")
                    .is_some_and(|a| !a.as_object().is_some_and(|o| o.is_empty()))
            {
                return Some(error(id, -32602, "Unknown tool or invalid arguments"));
            }
            let text = octo_core::capabilities()
                .to_str()
                .expect("valid UTF-8 in core");
            let value: Value = serde_json::from_str(text).expect("valid capabilities JSON in core");
            json!({"structuredContent":value,"content":[{"type":"text","text":text}]})
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":payload}))
}

/// The one session that a host option selects. A client can never choose or add one.
fn start(option: &str) -> Option<Box<dyn Endpoint>> {
    match Runtime::start(option) {
        Some(fixture) => Some(Box::new(fixture)),
        None => octo_browser::start(option),
    }
}

fn main() -> io::Result<()> {
    let mut options = std::env::args().skip(1);
    let mut session = options
        .next()
        .map(|s| start(&s).ok_or(io::ErrorKind::InvalidInput))
        .transpose()?;
    if options.next().is_some() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut bytes = Vec::new();
    let mut phase = Phase::New;
    loop {
        bytes.clear();
        if (&mut input)
            .take(MAX_FRAME + 1)
            .read_until(b'\n', &mut bytes)?
            == 0
        {
            return Ok(());
        }
        if bytes.len() as u64 > MAX_FRAME || bytes.last() != Some(&b'\n') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid MCP frame size or delimiter",
            ));
        }
        let response = match serde_json::from_slice(&bytes) {
            Ok(v) => respond(v, &mut phase, session.as_deref_mut().map(|s| s as _)),
            Err(_) => Some(error(Value::Null, -32700, "Parse error")),
        };
        if let Some(v) = response {
            serde_json::to_writer(&mut output, &v)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_messages_cannot_advance_initialization() {
        let mut state = Phase::New;
        let malformed = json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{
            "protocolVersion":VERSION,"clientInfo":{},"capabilities":{}
        }});
        assert_eq!(
            handle(malformed, &mut state).unwrap()["error"]["code"],
            -32602
        );
        assert!(state == Phase::New);
        state = Phase::Negotiated;
        let bad = json!({"jsonrpc":"2.0","method":"notifications/initialized","params":[]});
        assert!(handle(bad, &mut state).is_none());
        assert!(state == Phase::Negotiated);
        let invalid = json!({"jsonrpc":"1.0","id":{"nested":1}});
        assert!(handle(invalid, &mut state).unwrap()["id"].is_null());
    }

    #[test]
    fn tools_require_initialized_and_reject_unknown_calls() {
        let mut state = Phase::New;
        let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
        assert_eq!(
            handle(list.clone(), &mut state).unwrap()["error"]["code"],
            -32000
        );
        let init = json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{
            "protocolVersion":VERSION,"clientInfo":{"name":"test","version":"0"},"capabilities":{}
        }});
        assert_eq!(
            handle(init, &mut state).unwrap()["result"]["protocolVersion"],
            VERSION
        );
        assert_eq!(
            handle(list.clone(), &mut state).unwrap()["error"]["code"],
            -32000
        );
        assert!(
            handle(
                json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                &mut state
            )
            .is_none()
        );
        assert_eq!(
            handle(list, &mut state).unwrap()["result"]["tools"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let evil =
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"native_input"}});
        assert_eq!(handle(evil, &mut state).unwrap()["error"]["code"], -32602);
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;
    #[test]
    fn only_host_can_enable_fixture() {
        let mut state = Phase::Ready;
        let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
            "name":"octo_session","arguments":{"version":1,"request":{"op":"open",
            "target":{"app":"octo.fixture","window":"settings"}}}}});
        assert_eq!(
            respond(call.clone(), &mut state, None).unwrap()["error"]["code"],
            -32602
        );
        let mut disabled = Runtime::start("--fixture=disabled").unwrap();
        let reply = respond(call, &mut state, Some(&mut disabled)).unwrap();
        assert_eq!(reply["result"]["structuredContent"]["status"], "disabled");
        assert_eq!(reply["result"]["isError"], true);
    }

    #[test]
    fn the_browser_session_is_offered_with_its_own_target() {
        let list = json!({"jsonrpc":"2.0","id":1,"method":"tools/list"});
        let mut state = Phase::Ready;
        let mut browser = start("--browser=disabled").unwrap();
        let reply = respond(list, &mut state, Some(&mut *browser)).unwrap();
        let request = &reply["result"]["tools"][1]["inputSchema"]["properties"]["request"];
        let target = &request["properties"]["target"]["properties"];
        assert_eq!(target["app"]["const"], "octo.browser.fixture");
        assert_eq!(target["window"]["const"], "settings");
        let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"octo_session","arguments":{"version":1,"request":{"op":"open",
            "target":{"app":"octo.browser.fixture","window":"settings"}}}}});
        let reply = respond(call, &mut state, Some(&mut *browser)).unwrap();
        assert_eq!(
            reply["result"]["structuredContent"],
            json!({"status":"disabled"})
        );
        assert_eq!(reply["result"]["isError"], true);
        assert!(start("--browser=https://example.com").is_none());
    }
}
