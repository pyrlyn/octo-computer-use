# Windows UI Automation guest

Use the [Windows UIA guest workflow](../../.github/workflows/windows-guest.yml)
on a disposable GitHub-hosted Windows VM. The workflow allows manual runs
and checks relevant pushes to `codex/*-guest` branches. It uses a read-only
repository token with checkout credential persistence off. The test requires
the active console and Default input desktop. It never unlocks a session,
requests elevation, sends physical input or redirects focus.

After the transport parity checks, the job builds a fixed Win32 checkbox
fixture and the Rust `uia_guest` example. Only the sibling fixture executable
can be started. The test host checks the child PID and liveness, supplies its
HWND and rechecks the input desktop. Each provider compares the foreground
window, PID, UIA element identity, checkbox type and automation ID 101.
It uses TogglePattern for dispatch and fresh reads. A private pipe reports
the child's own attempt count and checked state independently.

| Scenario | Required result |
| --- | --- |
| 120 ms delay | Applied, fresh off → on, exactly one attempt including receipt replay |
| Disabled control or denied input | PermissionRequired or Denied, zero attempts |
| Wrong PID, changed focus or resized window before dispatch | Reject without input |
| 2.8 s delay | TimedOut and Unknown, later observe on, one attempt |
| Resize after dispatch | StaleSnapshot and Unknown, later observe on, one attempt |
| Eight-second stall in the fixture message loop | First read times out within three seconds. A second process can still read and reject input before the first resumes. |

A failed final verification blocks further toggles in the session. A later
observation can show the actual state. It cannot authorize a retry. A COM
call that never returns can hold its worker until the process exits.

## Geometry coverage

The default test sizes windows for 96 and 144 DPI on one display and uses
synthetic output rectangles. Select **dual** when manually running the
workflow for the separate mixed-monitor test. Pushes affecting the Windows
job on `codex/*-dpi-guest` branches also request that test.

On a disposable Windows Server 2025 VM only, the job checks the [Amyuni
package](../../THIRD_PARTY_NOTICES.md) digest and catalog signature, then
adds a second Windows display. The first is 1024×768 at 96 DPI. The second
is 1920×1080 at 144 DPI, positioned at (−1920, 80). The setup helper uses
the undocumented relative scale requests in DisplayConfig. A Windows
update may invalidate them. Unsupported requests, missing devices or
wrong measurements fail the job. No trust store changes or test signing.

The [native run](https://github.com/pyrlyn/octo-computer-use/actions/runs/50611710464)
moved the same window from the primary to the secondary output and back.
The fixture checks monitor membership, the received `WM_DPICHANGED` events
and the actual `GetDpiForWindow` values. Both old snapshots must fail.
At 150% scaling a DPI-unaware read [missed one of three consecutive
single-pixel resizes](https://github.com/pyrlyn/octo-computer-use/actions/runs/50611893075).
The provider now measures the frame in per-monitor-aware context and
restores the prior thread context. All three stale actions must be refused.
One fresh UIA action on the left output must change the checkbox exactly
once. Negative origin and gap tests use rectangles from `GetMonitorInfoW`.
Only the test links the pure coordinate helper. There is no physical input.
The CLI, MCP and Tessera do not select this adapter.
