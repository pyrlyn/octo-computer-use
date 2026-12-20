use std::io::Write;
use std::process::{Command, Output, Stdio};

fn exchange(bytes: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_octo-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn framing_diagnostics_stay_off_the_wire() {
    for input in [vec![b'x'; 65537], b"{}".to_vec()] {
        let output = exchange(&input);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
    let output = exchange(b"bad\n");
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["error"]["code"], -32700);
}
