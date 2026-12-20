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

The hosted x64 VM reported one 96 DPI display. The fixture uses Win32
`AdjustWindowRectExForDpi`, `SetWindowPos` and `GetWindowRect` to size and
measure real windows for 96 and 144 DPI. UIA must detect stale geometry
even on the same display. The test places those measured rectangles into
a synthetic two-output layout with a negative origin and gaps. Only the
test links the pure coordinate helper. Moving between actual monitors with
different scaling remains untested. Do not enable physical input based on
these results. The CLI, MCP and Tessera do not select this adapter.
