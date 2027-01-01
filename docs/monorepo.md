# Monorepo: Kotlin/Native CLI and Rust core

Rust owns the policy, platform adapters, and MCP. Kotlin/Native owns command routing and presentation. Tessera is optional for provisioning the inspector during the bootstrap; it is never required for machine JSON. Moon coordinates tasks across releaseable boundaries.

| Moon project | Package | Why it exists |
| --- | --- | --- |
| core | crates/core | Typed runtime capabilities, sessions and action semantics, without OS coupling. |
| ffi | crates/ffi | Stable C boundary for native clients; it owns export types and memory rules, not business logic. |
| adapter-windows | crates/windows | Pure geometry helper. The [UIA guest](../crates/uia/README.md) tests it without coordinate dispatch. |
| mcp | crates/mcp | Stdio discovery and opt-in synthetic sessions. |
| cli | apps/cli | Kotlin/Native executable linked to the Rust static library through cinterop. |
| terminal-ui | packages/terminal-ui | One interactive inspector implemented with Tessera, without loading it for JSON commands. |
| adapter-macos | crates/macos | AX guest prototype and optional ScreenCaptureKit provider. |
| adapter-capture | crates/capture | Observation policy and synthetic digit OCR. |
| adapter-uia | crates/uia | Windows UIA provider workers, separate from physical geometry. |
| adapter-linux | crates/linux | Portal lifecycle and AT-SPI prototype. |
| adapter-browser | crates/browser | Opt-in disposable browser fixture. |
| fixture-qa | tools/fixture-qa | Synthetic session verification and offline review. |
| mcp-probe | tools/mcp-probe | Deterministic protocol client and synthetic fixtures; no LLM, no account or desktop actions. |

## Build and check

Use the Rust, JDK, Gradle and Moon versions in the root mise manifest. Keep an ordinary compiler and platform linker on PATH. At the root, run:

```sh
moon run ffi:test mcp:test mcp-probe:test
moon run cli:smoke
moon run mcp-probe:smoke  # macOS or Linux
```

### Pull request checks

[ci.yml](../.github/workflows/ci.yml) runs `cargo test --locked --workspace`, the C ABI smoke test
and the Python tests on Linux when a pull request is opened or marked ready for review. Drafts and
later pushes start nothing. Comment `/ci` on the pull request to run it for the last commit.

The isolated browser fixture is its own check. It shows as skipped when the runner has no
`/usr/bin/chromium`. Chromium keeps its sandbox: Ubuntu 24.04 blocks the user namespaces it needs, so
the job loads an AppArmor profile that allows them for this one program. The Kotlin CLI, the
transport comparison and the macOS, Windows and Linux guest checks do not run there, so a green run
is not native acceptance.

The C ABI is documented in [octo.h](../crates/ffi/include/octo.h). The ABI exposes a version, borrowed immutable capability JSON and a versioned synthetic fixture handle. No arbitrary process execution, global input, or network listener is exposed. The real MCP probe compares its output against the C example or CLI's JSON receipt (see [probe instructions](../tools/mcp-probe/README.md)).

### Tessera inspector

On macOS/Linux, set OCTO_TESSERA_DIR to a checkout of Tessera at e1af8e55ecefdc5ae2434e22244107cbb98fd4c8 and run `moon run cli:build`. This uses a Gradle composite; it does not assume an unpublished Maven artifact exists. The inspector is explicit (`octo inspect`); `octo inspect --snapshot=octo.svg --size=84x24` requests a headless Tessera layout export, not a screenshot of a live desktop.

On Windows, begin with the same plain Kotlin CLI and the Rust GNU static library. Kotlin/Native uses mingwX64; Windows runtime proof is not implied by the target declaration. The Tessera module is not linked until Tessera has a native Windows console backend. Keep terminal behavior and Windows automation separate: Tessera owns terminal modes, key input and resizing; the Octo Rust adapter owns UI Automation, target identity, and screen input. Do not add a POSIX compatibility dependency to imply native parity.

## Verified Apple Silicon preview

![Octo Inspector rendered by Tessera](images/octo-inspect-macos.svg)

This frame is the actual Tessera headless export of Octo's compiled inspector on Apple Silicon,
with an 84-column by 24-row terminal and merged Tessera `e1af8e5`. It is not an image of a live
desktop or a native Windows frame. The displayed values came from the Rust C ABI, which also
matched structured MCP and Kotlin CLI JSON locally.

The bootstrap does not claim any live desktop adapters or input. The Windows terminal work is
tracked in [Tessera #11](https://github.com/pyrlyn/tessera/issues/11).

### Dependency integrity

Both Gradle projects lock dependency resolution, including the buildscript classpath.
Regenerate locks only on a deliberate dependency update, from the pinned Tessera-enabled
build with `gradle -p apps/cli --write-locks smokeCli`. Then rerun the plain and
Tessera builds without `--write-locks`. Treat lockfile differences as reviewed
dependency changes, not a workaround for a failed build.

### QA

The [fixture-qa package](../tools/fixture-qa/README.md) measures the same
workload through three transports. Run `moon run fixture-qa:test fixture-qa:verify`
to check the viewer and the built binaries together.

On a clean macOS checkout run `moon run mcp-probe:smoke fixture-qa:verify`
as a single invocation. Repeat with the pinned Tessera checkout. Both probes
depend on `cli:smoke`, which waits for `cli:build`. This orders the Gradle
invocations that write the same Kotlin/Native cinterop files. Separate Moon
processes must use separate worktrees if they build the CLI concurrently.
See [PR #19](https://github.com/pyrlyn/octo-computer-use/pull/19).

### Local browser test

The optional `adapter-browser` native test starts the standard macOS Google
Chrome binary or Linux `/usr/bin/chromium` in headless mode. No drivers or
provider SDKs are required. Use `moon run adapter-browser:isolated` only for
an authorized isolated fixture run. Check that the named test actually ran.
The normal workspace suite skips this explicit opt-in. A new profile and
context are created per test. The test asserts the profile is gone on close.
