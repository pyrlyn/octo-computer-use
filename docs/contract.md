# Proposed contract: v0

The v0 table below remains a proposal. See the v1 synthetic subset below. Default discovery uses C ABI: `octo_abi_version` and `octo_capabilities_json`; Kotlin CLI: `octo doctor --json`; MCP: `octo_capabilities`. The embeddable API uses the same operation inputs and response types as the CLI and MCP. MCP uses stdio per the [MCP transport specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports); CLI stdout carries result JSON, and diagnostics go to stderr.

| API | CLI | MCP tool |
| --- | --- | --- |
| capabilities | octo capabilities --json | octo_capabilities |
| list_targets | octo targets --json | octo_list_targets |
| open_session | octo session open --target TARGET --json | octo_open_session |
| observe | octo observe --session SESSION --json | octo_observe |
| act | octo act --request FILE --json | octo_act |
| close_session | octo session close --session SESSION --json | octo_close_session |

### What works today

Version 1 implements a part of this table, for the synthetic fixture only. Whether the other
operations are implemented on the fake adapter or leave the table is an open decision
([#47](https://github.com/pyrlyn/octo-computer-use/issues/47)).

| v0 operation | Version 1 |
| --- | --- |
| capabilities | Works as `octo doctor --json`, `octo_capabilities` and `octo_capabilities_json` |
| list_targets | Not implemented. The host names the one target |
| open_session, observe, close_session | Work as `open`, `observe` and `close` in the [session envelope](#session-envelope-v1) |
| act | Works as `act`, which toggles the one named checkbox. Click, scroll, text and key chords are not implemented |

The separate `octo targets`, `octo session open`, `octo observe`, `octo act` and `octo session close`
commands do not exist. One `octo session --json` process takes all envelopes, and so does the
`octo_session` MCP tool. An unknown operation returns `invalid_request` on every transport.
`cargo test -p octo-mcp --test parity` compares the results and errors of the Rust API, the C ABI
under the CLI and the MCP server.

### Proposed session handles

All transports share the same policy decisions. Session IDs are opaque. Multiple CLI invocations require a shared, per-user local session handle with a private IPC endpoint, or a persistent local CLI process; a new process must not silently acquire a fresh session or wider target scope.

## Action envelope

```json
{
  "version": "0",
  "session_id": "session-example",
  "snapshot_id": "snapshot-example",
  "request_id": "act-example-1",
  "action": {"type": "click", "target": {"element_id": "fixture-confirm"}}
}
```

A key session invariant: a snapshot is scoped to that session's specific target and generation. A coordinate carries its reference space from the observed window snapshot. A replacement window or unexpected focus invalidates it. MAC/Windows/Linux permission differences appear as capabilities or typed errors, not silent fallback.

Return a receipt with an outcome: `applied`, `not_applied`, or `unknown`. Return the resulting observation if one is available. Representative codes are `STALE_SNAPSHOT`, `TARGET_CHANGED`, `FOCUS_LOST`, `PERMISSION_REQUIRED`, `APPROVAL_REQUIRED`, `UNSUPPORTED`, `TIMED_OUT` and `SESSION_EXPIRED`. A repeated request ID in the same session must return the stored outcome, not replay input; reuse with a different payload fails. Observe again before deciding what to do after an unknown outcome.

## Bootstrap checks ([PR #1](https://github.com/pyrlyn/octo-computer-use/pull/1))

ABI 1 returns borrowed static UTF-8. The CLI checks the version before dereferencing,
reports `ABI_MISMATCH` or `ABI_CONTRACT_VIOLATION` on a null result (exit 1),
and rejects invalid arguments (exit 2). Inspect requires a Tessera build (exit 3
otherwise). Export sizes require a snapshot and each dimension in 1..512.
The MCP bootstrap accepts newline-terminated frames up to 65536 bytes including
the delimiter. Framing errors terminate on stderr. The probe compares the two
MCP result representations with the linked C and Kotlin outputs so a successful
handshake alone cannot pass the smoke test.

## Session envelope v1

The Rust API in [PR #10](https://github.com/pyrlyn/octo-computer-use/pull/10)
implements a narrower versioned subset of the v0 proposal. A host creates one
engine per exclusive target and grants observation and input separately. Requests
cannot set policy. Window identity includes its lifetime. Each line below is
one request with placeholders for opaque values from previous replies.

```jsonl
{"version":1,"request":{"op":"open","target":{"app":"octo.fixture","window":"settings"}}}
{"version":1,"request":{"op":"observe","session_id":"S"}}
{"version":1,"request":{"op":"act","session_id":"S","snapshot_id":"F","element_id":"notifications","request_id":"r1"}}
{"version":1,"request":{"op":"close","session_id":"S"}}
```

Replies carry lower snake case `status`, optionally `session_id`, `observation`
(snapshot_id, element_id and checked), or `request_id` and `outcome`. A session
lasts up to five minutes (fixture 60 seconds). Retain at most 256 action receipts
in memory, refuse overflow and discard on revocation, close or drop. The host
must issue a new grant after revocation. A missing input grant returns
`approval_required`, explicit refusal returns `denied`, OS refusal returns
`permission_required`. Actions consume observations. After an unknown outcome
read again. Matching request IDs within an active session return cached results.
Adapters must honor per-call deadlines and recheck identity immediately before
dispatch. A blocking provider needs its own isolation.

### Session lifecycle

One engine holds one grant and opens at most one session at a time. A successful `close`, a
revocation or an expired session ends the grant, not only the session. The request that finds the
session expired returns `session_expired`. After that, and after a close or a revocation, every
request that needs the session returns `denied`, and so does every new `open`. To continue, the host
builds a new engine with a new grant. For the synthetic transports that is a new process or a new
fixture handle.

## Persistent synthetic transports ([PR #11](https://github.com/pyrlyn/octo-computer-use/pull/11))

Use one process for a session. The fixture accepts only the v1 subset above.
The host supplies `--fixture=approved` or one of `disabled`, `observe-only`,
`denied`, `missing-permission`, `timeout`, `revoked` instead of approved.
These are synthetic scenarios, never OS permissions. Only the in-memory lab
implements the additional QA request `{"version":1,"request":{"op":"oracle"}}`.
It reads the fixture's actual boolean and input counter separately from receipts.

- Rust `fixture::Runtime::call` receives a single UTF-8 JSON request.
- ABI 1 adds versioned fixture functions in [octo.h](../crates/ffi/include/octo.h).
  Release the single-threaded handle once. Copy borrowed response bytes before
  calling again or freeing it. The capability string retains static lifetime.
- `octo session --json --fixture=approved` reads one request per line and
  flushes one response. Omission defaults to disabled. EOF releases the handle.
- `octo-mcp --fixture=approved` adds `octo_session` with the envelope as tool
  arguments. Errors retain structuredContent and set isError. Without that
  startup option the server exposes only octo_capabilities.

Limit requests to 65536 bytes and keep MCP frames, including JSON-RPC overhead
and the newline, within that size. No file input, daemon or network listener.

[PR #21](https://github.com/pyrlyn/octo-computer-use/pull/21) adds a macOS acceptance check for the default processes. Require
disabled CLI sessions and capabilities-only MCP discovery. Inspect the
test children's descriptors after a request. See the [guest procedure](../tools/fixture-qa/README.md).
The foreground AX example has no transport selector.

### macOS guest prototype

Pin the synthetic child, window and checkbox. A notification only triggers another read. The adapter never changes focus. [PR #20](https://github.com/pyrlyn/octo-computer-use/pull/20) verified one foreground AX toggle and an independent child count on macOS 26.5.2 arm64. Moving or resizing a bound window or control invalidates the snapshot. The test app requests foreground once on launch. The adapter refuses focus loss. Capture is separate. No background mode.

### Scoped observation

Read accessibility first. Require separate approval and OS permission before acquiring one window frame and recheck access before returning it. Keep pixels, local OCR and accessibility evidence distinct. OCR supports a fixed 3×5 counter font only. No recording, persistence or input authorization.

### Windows UI Automation

Bind the foreground HWND, PID, exact UIA checkbox and its TogglePattern per provider worker. [PR #25](https://github.com/pyrlyn/octo-computer-use/pull/25) tracks DPI, window and control bounds and enabled state through final verification. A geometry change before dispatch rejects the stale snapshot. After dispatch a change makes the outcome unknown. [PR #28](https://github.com/pyrlyn/octo-computer-use/pull/28) measures window bounds in physical pixels even when the caller is DPI-unaware. A one-pixel resize invalidates the snapshot. Read again. Further input stays blocked in that session. [Guest evidence](../crates/uia/README.md) includes the fixture's independent attempt count. A permanently stuck COM call can retain its dedicated worker until process exit. No physical input or Tessera changes.

### Linux portal and AT-SPI prototype

Bind one bus owner, exact active window and direct child. A Wayland grant requires a closure watcher. Close invalidates access without changing backends. [PR #23](https://github.com/pyrlyn/octo-computer-use/pull/23) requires direct-parent validation before binding and on each read. A valid Close returns ok and revokes the grant. For local portal shutdown call `native::close_portal` with its paired grant to revoke before waiting for D-Bus. A new grant requires a new snapshot. The [native checks](../crates/linux/README.md) cover AT-SPI and unstarted portal sessions. A reported source or device type confers no access.

The separate guest-only `--stream` check requires changing GTK paints before requesting manual approval of a single ephemeral window. A stalled compositor must fail even in `--stream-timeout` mode. Only the authorized portal stream can supply frame evidence. Reject a missing or ambiguous source type, a monitor, a restore token or an invalid node before opening the PipeWire remote. Use only that socket and node. Abort if logind no longer confirms an active, unlocked guest session. Require three matching fixture color changes, immediate denial on local close and termination of the consumer. No desktop input, frame storage, automatic retry or capture fallback.

In guest mode `--stream-revoke`, keep the verified stream open until the human stops it from the guest desktop. Show LIVE only after another buffer arrives. After verifying colors, inspect only sink counters and terminal notifications. Require both a real `Session.Closed` signal and a clean consumer exit following EOS or a PipeWire source resource error. Allow either order with at most five seconds between notifications. Check the same grant for `PermissionRequired` on observation and capture when the signal arrives and after shutdown. Watcher loss, bus EOF, stalled delivery or an early stop cannot prove external revocation.

### Isolated browser fixture

Use a fresh profile, a new browser context and a private pipe. Resolve the named checkbox once, recheck the page generation and verify state through a fresh observation and an independent event counter. Only the bundled local page is supported. No external URLs, persistent profile, desktop input or screenshot fallback. A DevTools reply that arrives after its call timed out is dropped. A DevTools message over 256 KiB is skipped, so the call it answers returns `timed_out` and later calls still work. A pipe that ended returns `unverified`, not `timed_out`.

The CLI, MCP and the C ABI serve this page too. The host starts them with `--browser=approved`, `observe-only`, `denied` or `disabled` in place of `--fixture=...`. The requests and replies are the same, and the only target is `{"app":"octo.browser.fixture","window":"settings"}`. There is no `oracle` request. `disabled` starts no browser. Without a supported browser every request returns `unsupported`; the session never falls back to another adapter.

A DevTools reply that arrives after its call timed out is dropped. A DevTools message over 256 KiB is skipped, so the call it answers returns `timed_out` and later calls still work. A pipe that ended returns `unverified`, not `timed_out`.

### Optional ScreenCaptureKit provider

The guest host must supply one previously approved synthetic window with matching PID, identity, dimensions and lifetime. Capture one frame only after AX fallback and a separate capture grant. The default build leaves this feature off.

[PR #22](https://github.com/pyrlyn/octo-computer-use/pull/22) verifies native 1× and 2× window captures in an authorized arm64
guest. Require a successful OS preflight before looking up the supplied
window ID and PID. Initialize CoreGraphics before constructing the filter
in a process without AppKit. A move, resize, focus loss or replacement
invalidates the previous scope. `Pixels::counter` accepts a top-left
window-point origin and 1 to 16 complete 3×5 digit cells, including
their gutters. Keep `Pixels` evidence if recognition fails. No image
is written to disk. The guest capture test denies input.
