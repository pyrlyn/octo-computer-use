# Implementation roadmap

This is the delivery queue, not a list of implemented features. Details and acceptance belong to the individual issues. See [references](references.md) for what is and is not imported.

## Remaining work

As of 2026-12-31 the first queue below is complete: every issue in it is closed. The session core, the
three transports and the native guest checks on macOS, Windows and Linux work, but the CLI and MCP
still serve synthetic sessions only, live adapters are disabled, and there is no release.

### P1: from synthetic to live

- [ ] **Run the tests on pull requests.** Only the website and a manually started Windows guest job run
  today. Done when a pull request runs `cargo test --workspace` on Linux and the Python tool tests.
  Source: [review notes](review/2026-12-27-review-notes.md), item 3.
- [ ] **First live session on macOS.** Connect the Accessibility adapter to the CLI and MCP for one
  explicitly approved window. Done when observe, toggle and verify pass through both transports in an
  authorized guest, and the default start still exposes capabilities only.
  Source: [architecture](architecture.md), milestone M1; [README](../README.md).

### P2: planned scope

- [ ] **Live sessions on Windows, Linux and in the browser.** Put the adapters behind the same transports,
  one pull request each, with capabilities reported per session.
  Source: [architecture](architecture.md), "After M1".
- [ ] **The rest of the contract.** Target discovery, click, scroll, non-secret text and key chords; v1
  covers one toggle. Done when the v0 table is implemented or trimmed. State there that a closed or
  expired session needs a new engine. Source: [contract](contract.md); review notes, item 4.
- [ ] **Browser pipe recovery.** A late reply shifts every later call by one, and a message over 256 KiB
  stops the reader without a signal. Done when both cases have a test and a distinct result.
  Source: review notes, items 1 and 2.
- [ ] **License and first installable build.** The repository has no license file of its own and no tag.
  Source: [status](Status.md).

### P3: polish

- [ ] **Terminal inspector on Windows.** It was waiting for a Windows backend in Tessera;
  [Tessera #11](https://github.com/pyrlyn/tessera/issues/11) is now closed.
  Source: [monorepo guide](monorepo.md), "Tessera inspector".

### In progress

[#35](https://github.com/pyrlyn/octo-computer-use/pull/35) holds an unfinished SonarQube workflow; it
needs a decision to finish or close it. No feature pull request is open.

## Completed first queue

- [x] [#2 [Core] Session model, action receipts and policy fixtures](https://github.com/pyrlyn/octo-computer-use/issues/2) — A deterministic fake adapter proves wrong target, focus loss, stale refs, denies, and unknown/not-applied outcomes independently.
- [x] [#3 [API, CLI, MCP] Expose one contract through three transports](https://github.com/pyrlyn/octo-computer-use/issues/3) — Fixture results and typed errors match over all three entry points. One CLI JSON result, clean MCP stdout, no network listener by default.
- [x] [#4 [macOS] Accessibility-first adapter in a synthetic guest](https://github.com/pyrlyn/octo-computer-use/issues/4) — On an unlocked authorized Apple Silicon guest, toggle a synthetic app control and verify the new state. Test lost focus, permission denial, and 1×/2× screenshots separately.
- [x] [#5 [Windows] UI Automation, deadlines and native window proof](https://github.com/pyrlyn/octo-computer-use/issues/5) — Verify the same UI outcome in Windows; a hung provider does not stop an independent target. Cover mixed DPI, negative origins, monitor gaps and blocked input.
- [x] [#6 [Linux] AT-SPI, per-session capabilities and Wayland/X11](https://github.com/pyrlyn/octo-computer-use/issues/6) — Separate native results for GNOME Wayland, KDE Wayland and X11; unsupported operations return explicit errors. Test fresh snapshot IDs, off-target rejection and text readback.
- [x] [#7 [Browser] Isolated executor and semantic locators](https://github.com/pyrlyn/octo-computer-use/issues/7) — Use a local fixture in an isolated browser, observe/action/verify end state, and prove transient UI or target change invalidates older refs.
- [x] [#8 [QA] Cross-platform fixture pack and verifiable action traces](https://github.com/pyrlyn/octo-computer-use/issues/8) — Report functional pass/deny/error rates, p50/p95 observation and action-to-verified-state, and artifact sizes. Test the same workload per transport with pass/skip split. Store no real-session traces.
- [x] [#9 [Capture] On-demand scoped screenshots and optional local OCR](https://github.com/pyrlyn/octo-computer-use/issues/9) — Test OCR fallback on a synthetic fixture and refusal on missing capture permission. No persistence by default. No Screenpipe or Weylus code in this slice.

Start with the fake core and the three transport contracts. In parallel, scope platform fixtures but do not implement three operating systems at once. Deliver the macOS vertical slice first; claim Windows/Linux capabilities only after their own native runs.

[PR #10](https://github.com/pyrlyn/octo-computer-use/pull/10) adds a Rust session model and synthetic policy tests. [PR #11](https://github.com/pyrlyn/octo-computer-use/pull/11) routes v1 synthetic sessions through Rust, ABI, Kotlin and MCP. Live adapters remain disabled. Tessera's separate Windows terminal adaptation must preserve Linux/macOS behavior and pass native Windows acceptance.

[PR #12](https://github.com/pyrlyn/octo-computer-use/pull/12) exercises 29
fresh synthetic sessions per transport with a separate lab state check.
Use [fixture QA](../tools/fixture-qa/README.md) for the measurements. These
numbers cover the local synthetic workload only.

[PR #21](https://github.com/pyrlyn/octo-computer-use/pull/21) verified all 87 scenarios on macOS 26.5.2 arm64 with no skips,
checked C ABI and Kotlin capability output against MCP, and found only
stdio transport with no Internet sockets at the sample points. The real
foreground action and fresh AX observation are separate evidence from
[PR #20](https://github.com/pyrlyn/octo-computer-use/pull/20).

### macOS guest prototype ([PR #13](https://github.com/pyrlyn/octo-computer-use/pull/13), #4)

Pin the synthetic child, window and checkbox. A notification only triggers another read. The adapter never changes focus.

Run `moon run adapter-macos:test core:test` for deadline, state and 1×/2× mapping tests. [PR #20](https://github.com/pyrlyn/octo-computer-use/pull/20) verified one foreground AX toggle and an independent child count on macOS 26.5.2 arm64. Moving or resizing a bound window or control invalidates the snapshot. The test app requests foreground once on launch. The adapter refuses focus loss. Capture is separate. No background mode.

### Scoped observation ([PR #14](https://github.com/pyrlyn/octo-computer-use/pull/14), #9)

Read accessibility first. Require separate approval and OS permission before acquiring one window frame and recheck access before returning it. Keep pixels, local OCR and accessibility evidence distinct.

`moon run adapter-capture:test` covers synthetic 1×/2× digits, uncertain pixels and revocation. OCR supports a fixed 3×5 counter font only. No recording, persistence or input authorization.

### Windows UI Automation ([PR #15](https://github.com/pyrlyn/octo-computer-use/pull/15), #5)

Bind one foreground HWND, PID, DPI and checkbox pattern per provider worker. An uncertain toggle blocks further input for that session. Read state again.

[PR #25](https://github.com/pyrlyn/octo-computer-use/pull/25) verified the [native Windows guest](../crates/uia/README.md) on x64. The test covered delayed readback, a real stalled window, wrong owner, lost focus, disabled input, mid-action resize and no retries after uncertainty. [PR #28](https://github.com/pyrlyn/octo-computer-use/pull/28) adds a separate two-monitor guest check for #26. Move the same window between Windows outputs at 96 and 144 DPI. Reject stale actions on both transitions and on single-pixel resizes. Use the actual output rectangles for the negative origin and gap. A permanently stuck COM call can retain its dedicated worker until process exit. No physical input or Tessera changes.

### Linux portal and AT-SPI prototype ([PR #16](https://github.com/pyrlyn/octo-computer-use/pull/16), #6)

Bind one bus owner, exact active window and direct child. A Wayland grant requires a closure watcher. Close invalidates access without changing backends.

`moon run adapter-linux:test` covers GNOME/KDE/X11 classification, exact text, off-target refusal and reauthorization. [PR #23](https://github.com/pyrlyn/octo-computer-use/pull/23) verified [native guest profiles](../crates/linux/README.md) in nested GNOME Wayland, virtual KDE Wayland and Openbox X11. Fresh AT-SPI text and off-target refusal passed separately. Both Wayland profiles exercised ashpd session creation, close and renewal. The default checks stop before Start.

[PR #29](https://github.com/pyrlyn/octo-computer-use/pull/29) adds an explicit guest-only check for [#27](https://github.com/pyrlyn/octo-computer-use/issues/27). Request one synthetic Wayland window with manual consent, verify changing frames through the portal socket and require shutdown after local revocation. Both Wayland profiles rejected unattended Start on timeout. See the [live results](../crates/linux/README.md#live-window-check) for each desktop. No physical input or persistent grants.

[PR #30](https://github.com/pyrlyn/octo-computer-use/pull/30) restores frame completion on the private KWin 5 software display. A Wayland fixture must repaint across two color changes before Start. The stalled-display check fails before Start. With the fix, manual selection on KDE returned a successful Start. Both GNOME and KDE delivered four matching frames with three color changes and stopped streaming after local revocation.

[PR #33](https://github.com/pyrlyn/octo-computer-use/pull/33) added `--stream-revoke` for [#32](https://github.com/pyrlyn/octo-computer-use/issues/32). GNOME and KDE both passed [external revocation during a live window stream](../crates/linux/README.md#manual-revocation). After three verified color changes the guest desktop stopped sharing. Both probes received `Session.Closed`, refused observation and capture on the original grant and confirmed PipeWire shutdown. A viewer disconnect or a lost bus alone cannot pass the check.

### Browser session behind the transports (#46)

The CLI, MCP and the C ABI serve the bundled browser page with `--browser=...`. Still open in
[#46](https://github.com/pyrlyn/octo-computer-use/issues/46): a run through the transports with a
real browser, and the Windows and Linux sessions.

### Isolated browser fixture ([PR #17](https://github.com/pyrlyn/octo-computer-use/pull/17), #7)

Use a fresh profile, a new browser context and a private pipe. Resolve the named checkbox once, recheck the page generation and verify state through a fresh observation and an independent event counter.

Run `moon run adapter-browser:isolated` explicitly with macOS Chrome or Linux Chromium. Only the bundled local page is supported. No external URLs, persistent profile, desktop input or screenshot fallback.

### Optional ScreenCaptureKit provider ([PR #18](https://github.com/pyrlyn/octo-computer-use/pull/18), #9)

The guest host must supply one previously approved synthetic window with matching PID, identity, dimensions and lifetime. Capture one frame only after AX fallback and a separate capture grant.

`moon run adapter-macos:capture-test adapter-capture:test` compiles the feature and checks simulated refusals and 1×/2× geometry on macOS. The default build leaves this feature off.

[PR #22](https://github.com/pyrlyn/octo-computer-use/pull/22) ran the [guest example](../crates/macos/README.md) on macOS 26.5.2
arm64 with actual 1× and 2× display modes. Original and resized Settings
frames yielded a local counter value of 42. AppKit hit-testing the mapped
preview point identified Notifications without input. Wrong ID, stale size,
a withdrawn grant and missing OS permission all stopped observation.
The command-line host now initializes CoreGraphics before building the
window filter. No full-screen capture, general OCR or background claim.
