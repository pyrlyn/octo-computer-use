# Review notes (Dec 27)

Scope: the workspace at `6bbdd31`, mainly the session engine (`crates/core`), the MCP server, the C ABI, the browser DevTools pipe and the Python tools; the platform adapters (macOS AX, UI Automation, AT-SPI/portal) were read but cannot be exercised here. No bugs that give a wrong result were confirmed. The Python tool tests pass locally (`tools/fixture-qa`: 10, `tools/mcp-probe`: 8).

## 1. A late DevTools reply desynchronises the pipe for the rest of the session

`crates/browser/src/pipe.rs:115-123`: `call` waits for the next reply with `recv_timeout`. When a reply arrives after its deadline it stays in the channel, so the next `call` receives it, sees a different `id` and returns `TargetChanged`; every later call is then one reply behind and fails the same way. Suggestion: discard queued replies whose `id` is lower than the current sequence before matching, or mark the pipe dead after the first timeout and report that explicitly.

## 2. Large DevTools messages silently stop the reader thread

`crates/browser/src/pipe.rs:76-80` reads each message with `take(262144)`. A message over 256 KiB (any event, not only replies) ends the reader thread without a signal, and every later call reports `TimedOut`. Suggestion: skip oversized messages instead of stopping, or record the failure so `call` can return a distinct status.

## 3. No CI runs the tests on pull requests

The only workflow, `windows-guest.yml`, runs on manual dispatch and on `codex/*-guest` pushes. The Rust unit and integration tests, the C ABI smoke test and the Python tool tests run nowhere automatically. Suggestion: add a pull-request workflow (through the shared CUE config) that runs `cargo test --workspace` on Linux and the Python tests.

## 4. `Close` ends the engine, not only the session

`crates/core/src/session.rs:175-182`: `revoke` sets `policy.denied`, and both `Close` and session expiry call it, so after a normal close every later `Open` returns `denied`. The tests (`expired_closed_and_superseded_requests`) pin this, so it looks deliberate ("one bounded authority per engine"), but `docs/contract.md` does not say that a host must build a new engine after a close or an expiry. Suggestion: state it in the contract next to the session lifecycle.
