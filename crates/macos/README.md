# Foreground AX acceptance in an isolated guest

Build on Apple Silicon from the workspace root. These commands only compile
the two programs. No GUI access is needed on the build machine.

```sh
moon run mcp-probe:smoke fixture-qa:verify
mkdir -p build/qa
swiftc -target arm64-apple-macosx14.2 crates/macos/fixture/main.swift -o build/qa/octo-fixture
MACOSX_DEPLOYMENT_TARGET=14.2 cargo build --locked -p octo-macos --example guest
cp target/debug/examples/guest build/qa/guest
```

Copy only this pair to a private directory in a clean, explicitly approved
Apple Silicon macOS guest. Use the existing unlocked console. The runner
requires a VirtualMac model and a logged-in console with no lock indication.
Those checks cannot establish isolation or consent. Verify both separately.
Never automate login or permission prompts. Do not share the host desktop,
files, clipboard or credentials. Stop if the test app loses focus unexpectedly.

* In a context without Accessibility access, run `./guest --expect-no-ax`.
  Expect `PermissionRequired` and zero input.
* In an already authorized context, `./guest --foreground-ax` launches a
  synthetic AppKit child for each case. This explicitly approves reading
  that fixture and pressing Notifications once in its Settings window.
  The application explicitly requests foreground at launch. The adapter
  never changes focus.
  A pipe to the tracked child supplies independent counters and state.
  Require one Settings action, zero Other actions, a new AX read and a
  cached receipt on duplicate delivery. Stop on an uncertain result.

The negative cases cover a wrong window, ambiguous ID, lost focus, disabled
control, superseded snapshot, move, resize, replacement, withdrawal of guest
authorization, session revocation and a three-second provider stall. Each
must reject before input. The stall must fail in under two seconds. These
are distinct from changing macOS privacy settings. The runner never changes
those settings. No native CLI/MCP binding or background support is implied.

## One-frame observation, macOS 14.2 and newer

`moon run adapter-macos:capture-test adapter-capture:test` compiles the optional
`guest-capture` bridge and checks identity and geometry with synthetic values.
It never opens a window or invokes screen capture.

Only inside the authorized guest, the embedding host provides one previously
selected SCWindow with the child PID and window ID from its fixture lifecycle.
Set the scope to the actual pixel dimensions and scale, and change its generation
on resize, move, replacement, focus loss or grant changes. The host callbacks
must be bounded. Reject unverified identity or permission and return the current
AX result first. Return no AX text only when a legitimate visual fallback is
needed. The caller must discard pixels after use. A two-second deadline limits
waiting for the image. A late framework completion cannot authorize a retry.

## Native capture acceptance

Build the same Swift fixture and replace only the guest runner with the
feature-enabled version before transferring the pair.

```sh
MACOSX_DEPLOYMENT_TARGET=14.2 cargo build --locked -p octo-macos --example guest --features guest-capture
cp target/debug/examples/guest build/qa/guest
```

In the isolated guest, run `./guest --expect-no-capture` in a context
without Screen Recording permission. Expect refusal before window lookup.
Use `./guest --foreground-capture` only with prior AX and capture approval
for this fixture. It denies input, checks AX first and reads the bitmap
counter only from the pinned Settings window. A missing grant, other window
ID, stale geometry or withdrawn authorization must not produce a frame.
Stop on loss of focus or a system prompt. Never automate a grant.

Repeat in actual 1× and 2× guest display modes. Restore the original guest
mode afterwards. The runner reads the window backing scale from AppKit.
It verifies the counter both before and after resize, maps a half-size
preview point and checks the result with AppKit hit-testing. Each observed
frame is scoped to a single window. No screenshots or OCR payloads are saved.

On macOS 26.5.2 arm64 the two 1× frames were 320×192 and 400×232 pixels.
The two 2× frames were 640×384 and 800×464 pixels. The counter read 42
and the point hit Notifications in all four cases with zero actions.
