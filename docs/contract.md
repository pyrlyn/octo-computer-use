# Proposed contract: v0

The session and action names below are proposed. The bootstrap implements only capability discovery: C ABI: `octo_abi_version` and `octo_capabilities_json`; Kotlin CLI: `octo doctor --json`; MCP: `octo_capabilities`. The embeddable API uses the same operation inputs and response types as the CLI and MCP. MCP uses stdio per the [MCP transport specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports); CLI stdout carries result JSON, and diagnostics go to stderr.

| API | CLI | MCP tool |
| --- | --- | --- |
| capabilities | octo capabilities --json | octo_capabilities |
| list_targets | octo targets --json | octo_list_targets |
| open_session | octo session open --target TARGET --json | octo_open_session |
| observe | octo observe --session SESSION --json | octo_observe |
| act | octo act --request FILE --json | octo_act |
| close_session | octo session close --session SESSION --json | octo_close_session |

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
