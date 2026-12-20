#![forbid(unsafe_code)]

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

fn handle(msg: Value, phase: &mut Phase) -> Option<Value> {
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
        "tools/list" => json!({"tools":[{
            "name":"octo_capabilities", "description":"Read the currently available Octo capabilities.",
            "inputSchema":{"type":"object","properties":{},"additionalProperties":false},
            "annotations":{"readOnlyHint":true}
        }]}),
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

fn main() -> io::Result<()> {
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
            Ok(v) => handle(v, &mut phase),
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
