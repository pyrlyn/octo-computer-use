# Architecture and first milestone

The agent decides what to do. Octo performs a single authorized action and returns evidence of its result. The host grants a bounded session, and the runtime never stretches that permission to another app, window, or machine.

| Module | Owns |
| --- | --- |
| Contract | Versioned request/result types, stable error codes, capability discovery and portable fixtures. |
| Core | Target identity, session expiry, policy, action serialization per target, deadlines and redacted receipts. No OS or model SDK dependency. |
| Platform adapters | Accessibility tree, focus identity, input and target-scoped screen capture, via supported platform APIs. |
| Transports | An embeddable local API, non-interactive JSON CLI, and MCP over stdio. No duplicate permission logic; no network listener by default. |
| Test harness | Fake adapter for parity and policy tests; isolated native synthetic application for real verification. |

## Features

1. Discover authorized surfaces and capabilities. Open a short, revocable session for one unambiguous window. Observation is read-only and does not activate an unrelated app.
2. Read an accessibility tree, with optional screenshots when visual state is material. Prefer stable accessibility references over coordinates. Return actual window bounds, scale and a snapshot ID if coordinates are available.
3. Click, scroll, type non-secret text and send a supported key chord. Execute one action at a time. Reject stale references, target changes and unexpected focus loss, rather than redirecting input.
4. Return a fresh target-scoped observation after each action, or distinguish “action may have applied; observation unavailable” from “no action executed.” Never silently retry a potentially applied action.
5. Surface missing OS permissions and unsupported capabilities in plain language. Pause for manual authentication or a sensitive action requiring user control. Never unlock a locked desktop or bypass the OS prompt.

## Implementation order

- **M0:** deterministic fake adapter and conformance suite. Assert the same result and error semantics across API, CLI and MCP. Cover stale snapshots, wrong focus, denial, cancellation, retry/idempotency and redacted diagnostics.
- **M1:** one real macOS flow: discover an explicitly authorized synthetic test window, read a named control, click it, read the changed value. Add a screenshot fallback test at 1×/2× and a second-window negative control proving no off-target input. Keep screenshots transient unless explicitly requested.
- **After M1:** Windows UI Automation, Linux desktop integration with honest per-session capability reporting (especially Wayland), and a separate browser adapter. Measure first observation and action-to-verification before optimizing, including focus side effects and screenshot payload size.

## Language recommendation

Rust is the first choice for the core and transports: typed errors and ownership fit the session and adapter boundaries, with an existing ecosystem for CLI and protocol work. It does not eliminate the need for native platform APIs. Zig is a good candidate for a narrowly scoped low-level component if measurements justify it, not a requirement. Kotlin/Native is viable for a platform adapter with existing Kotlin expertise; it is not the first choice for the system core. The wire contract is language-independent. Select native adapter languages based on API support and measured behavior, not uniformity for its own sake.
