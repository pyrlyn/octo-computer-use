# Feature references

Compare user-visible behaviors, not implementation languages. These references inform the design. The sole code adaptation is credited in the third-party notices; no external provider is required.

| Reference | Adopt as an Octo feature | Do not inherit |
| --- | --- | --- |
| [Gemini Computer Use preview](https://github.com/google-gemini/computer-use-preview) and [model integration guide](https://ai.google.dev/gemini-api/docs/computer-use) | Separate the decision maker from execution; give the agent new observation evidence after an action; use an isolated browser fixture to test the loop. | Model-specific action schemas, an API key requirement, or pixels as the only way to identify controls. |
| [Open Computer Use](https://github.com/iFurySt/open-computer-use) | Accessibility-first interaction, a reusable MCP entry point, and separated platform adapters. Test whether targeting can avoid disturbing foreground work. | Locked-session control, automatic security grants, client configuration changes without consent, or assuming all platforms can perform the same actions. |

Octo's focus: one portable contract for three entry points; explicit target scope and freshness; reproducible tests for failure cases as well as the happy path.

## Platform map

| Target | Source and behavior to borrow | Scope and validation |
| --- | --- | --- |
| Shared API/CLI/MCP | [Vercel agent-desktop](https://github.com/vercel-labs/agent-desktop): snapshot-bound element IDs, an explicit ambiguity error, compact subtree views, and one JSON result per CLI call. Open Computer Use adds an MCP interoperability reference. | Prefer the same behavior through all three transports. A fresh ref is required; no retry of uncertain actions. |
| macOS | Vercel and Open Computer Use: Accessibility-first controls and minimal focus disturbance. [Cua Driver](https://github.com/trycua/cua): native observation and an isolated guest for verification. | Accessibility and capture are separate capabilities. No locked-session operation. Test focus ownership and target-scoped 1×/2× captures in a guest. |
| Windows | Vercel's Rust UI Automation adapter and coordinate model. A small pure coordinate calculation is adapted in [octo-windows](../crates/windows/src/lib.rs); see [notices](../THIRD_PARTY_NOTICES.md). | UI Automation patterns first. Test DPI, negative monitor origins, monitor gaps and mixed-monitor focus in a native guest before implementing physical input. |
| Linux | [agent-sh/computer-use-linux](https://github.com/agent-sh/computer-use-linux) (Rust, MIT): separate AT-SPI, windowing, capture and input readiness; expose concrete blockers; prefer scoped semantic actions and fresh snapshot IDs. | Validate Wayland and X11 separately, with GNOME and KDE as first Wayland test targets. No privileged injection fallback or automatic compositor changes. |
| Browser | [Gemini preview](https://github.com/google-gemini/computer-use-preview): executor loop in an isolated Playwright session. Prefer semantic locators where available. | Use a separate browser adapter, not a special case in desktop coordinates. No Gemini runtime dependency. |
| Cross-platform QA | [trycua/cua](https://github.com/trycua/cua): reusable guest fixtures and comparable evaluations. | Compare first observation, action-to-confirmed-state, focus side effects, payload bytes and denied/unsupported results. Keep guest provisioning external to the core. |

No Linux, Gemini, Open Computer Use, Cua or Screenpipe code is vendored here. Before future imports, review the exact source file and dependency notices at a pinned revision. Do not assume one repository-level license covers Cua Spaces, benchmarks or perception artifacts.

## Capture and OCR: a separate scope

[Screenpipe](https://github.com/screenpipe/screenpipe) combines event-triggered capture, accessibility data and OCR fallback. For Octo, consider only **on-demand, target-scoped capture** and optional OCR when both the accessibility adapter and authorized screenshot policy permit it. Keep accessibility, OCR and pixel provenance distinct; OCR text alone cannot authorize a click. Continuous recording, microphone/audio ingestion, cross-session history, and durable search are explicitly outside the first release. Consider a separate opt-in module only after a retention and consent design. The upstream [source license](https://github.com/screenpipe/screenpipe/blob/main/LICENSE.md) limits allowed uses; this is a feature reference, not a code source.

## Additional implementation and evaluation references

| Reference | Use in Octo | Keep outside the core |
| --- | --- | --- |
| [Agent-S](https://github.com/simular-ai/Agent-S) | QA: score task success by observable end-state, not intermediate clicks; use fixed test fixtures. | Planner, models, and self-generated interface changes. |
| [Windows-MCP](https://github.com/CursorTouch/Windows-MCP) | Windows: bound UI Automation connection and transaction waits; test one hung provider alongside a normal target. | No upstream Python runtime or general-purpose shell exposure. |
| [RobotGo](https://github.com/go-vgo/robotgo) | All native adapters: separately declare tested input/capture features, account for X11 vs. Wayland, and reject unsupported capabilities. | No Go runtime, global hooks or privileged fallback. |
| [Weylus](https://github.com/H-M-H/Weylus) | Linux/optional remote QA: selected-window capture and coordinate mapping as design references. | No agent-to-desktop remote streaming in M0/M1; no AGPL source imported. |
| [Fara](https://github.com/microsoft/fara) | Browser/QA: a per-step action/observation trace with a separate end-state verdict for replayable synthetic scenarios. | No model dependency, downloaded real trajectories, or continuous recording. |

[Claude Code permissions](https://code.claude.com/docs/en/permissions) informed
the per-app opt-in and explicit denial precedence in #2. Octo owns both the
policy and its tests. No shell hooks or external permission engine are used.

[AXorcist NotificationWatcher](https://github.com/openclaw/AXorcist/blob/main/Sources/AXorcist/Core/NotificationWatcher.swift)
informed scoped observer lifetime. Octo registers only the exact checkbox while
waiting for readback and releases the observer even on failure. No watcher code
copied. The guest prototype uses accessibility-sys 0.2 and Core Foundation
bindings for the Apple API.

[FlaUI](https://github.com/FlaUI/FlaUI) informed the delayed UIA toggle
test design. The Windows guest fixture in `crates/uia/fixture.c` emits an
attempt marker and the eventual checked state independently of the Rust
pattern reader. Require one attempt and changed state under the exact child
window. Run a second fixture separately and withhold authorization on target
replacement. No .NET code or runtime imported.

### Linux portal evaluation

[ashpd 0.14.3 Session](https://docs.rs/ashpd/0.14.3/ashpd/desktop/struct.Session.html)
provides a typed stream for [portal closure](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Session.html).
The Linux-only dependency uses the async-io runtime and RemoteDesktop and
ScreenCast interfaces. The host must subscribe before enabling a Wayland
grant, drive the watcher independently and bind fresh uncached AT-SPI proxies.
Subscription failure, watcher loss or closure terminates the grant. Require a
new user-authorized session after revocation. The host owns portal creation,
start response validation and invalidation on child or bus replacement.
Ordinary unit tests never contact the desktop. The [guest checks](../crates/linux/README.md)
use real portal backends. Live mode accepts only a single nonpersistent window.
The GStreamer consumer uses the file descriptor from OpenPipeWireRemote and
the node from Start. Only aggregate verification counts leave the consumer.
The GTK and GStreamer test programs are original. The guest uses distribution
packages for the renderers, portals and media stack. The [KWin output
implementation](https://github.com/KDE/kwin/blob/v5.27.11/src/backends/x11/windowed/x11_windowed_output.cpp#L262-L266)
explains why the X11 seat needs Present completion events. The guest helper
uses libxcb for timing on the private KWin output. No upstream source was copied.

For [#32](https://github.com/pyrlyn/octo-computer-use/issues/32),
[Mutter 46 window stream sizing](https://github.com/GNOME/mutter/blob/46.0/src/backends/meta-screen-cast-window-stream.c#L233-L243)
explains why the fixed window in the larger GNOME profile arrives in a
monitor-sized buffer. Check the exact format for that profile and keep both
sample points inside the GTK surface. The request still rejects monitor
sources. [KDE portal 5.27.11](https://github.com/KDE/xdg-desktop-portal-kde/blob/v5.27.11/src/session.cpp#L146-L173)
publishes its End action through a status notifier. Run a Plasma tray for the
operator in that profile. Both references informed the guest configuration.
No upstream code was imported.

| Environment | Native evidence | Fallback |
| --- | --- | --- |
| GNOME Wayland | AT-SPI, portal timeout, live window stream, client close and desktop revocation | None |
| KDE Wayland | AT-SPI, repaint check, portal timeout, live window stream, client close and desktop revocation | None |
| X11 | AT-SPI, unsupported input, no ScreenCast in this profile | None |

For [#7](https://github.com/pyrlyn/octo-computer-use/issues/7) the Gemini
preview informed the semantic observe/action/readback loop. The Rust adapter
uses a private browser pipe with a compiled-in page. The event counter is the
fixture's independent outcome check. No upstream browser code was copied.
