# Synthetic QA and offline review

Use Python 3.10+ and the [monorepo toolchain](../../docs/monorepo.md). From the
repository root, run the unit suite and then build and exercise all transports.

```sh
moon run fixture-qa:test
moon run fixture-qa:verify
```

The verifier runs the Rust example, Kotlin/Native CLI linked through the C ABI,
and MCP stdio server from their fixed workspace debug build locations. Leave
Cargo's target directory at its default. No model or desktop is involved. The
runner accepts no executable, path, scenario or input from the caller. Each
fresh child gets a five-second transaction budget and 64 KiB frame limit.
Any failed or skipped check makes the command exit nonzero. A missing binary
skips that transport. A protocol failure stops that transport and leaves the
remaining cases skipped.

## Default processes on macOS

Run `moon run mcp-probe:smoke fixture-qa:defaults-macos`. After the ordinary
fixture checks, the CLI gets no scenario, MCP gets no options, and the Rust
lab gets its required disabled scenario. Require disabled session replies
or a capabilities-only tool list and check EOF for stray output.
After each round trip the test asks `/usr/sbin/lsof` only for that child's
descriptor numbers and types. It requires stdin and stdout pipes and no
IPv4 or IPv6 sockets at that instant. A single sample cannot rule out
transient sockets. An unavailable or incomplete sample fails the check.

To repeat the transport checks in a clean, matching arm64 macOS guest,
build with the command above. Transfer only these files from the workspace,
preserving relative paths, to a private directory. No shared host folder or
desktop permissions are needed.

```sh
COPYFILE_DISABLE=1 tar -czf target/debug/transport.tar.gz \
  target/debug/examples/lab target/debug/octo-mcp target/debug/abi-smoke \
  apps/cli/build/bin/host/debugExecutable/octo.kexe tools/mcp-probe/probe.py \
  tools/fixture-qa/defaults.py tools/fixture-qa/review.py tools/fixture-qa/run.py
```

Inside the guest with Python 3.10+ and the trusted build archive, run

```sh
set -eo pipefail
tar -xzf transport.tar.gz
python3 tools/fixture-qa/run.py
python3 tools/fixture-qa/defaults.py
target/debug/abi-smoke | python3 tools/mcp-probe/probe.py --expect-stdin
apps/cli/build/bin/host/debugExecutable/octo.kexe doctor --json | python3 tools/mcp-probe/probe.py --expect-stdin
```

[Foreground AX acceptance](../../crates/macos/README.md) is a separate
guest-only test with an explicit grant. No transport option selects it.

## Reading the report

Each transport gets the same 29 synthetic cases. Twenty approved toggles provide
latency samples. The eight expected refusals cover disabled mode, observation
only, explicit denial, missing OS permission, revoked access, wrong app, wrong
window and a superseded snapshot. A simulated timeout returns an unknown receipt
after one input. The verifier reads back state and sends no further action in
that case. It repeats the known successful request ID to check idempotency.

- `passed` counts contract checks including expected refusals and the deliberate
  timeout. Functional `rates` count applied, refused and error outcomes among
  attempted cases. A protocol failure also counts as an error.
- `observation_us` measures the first successful observation in each session.
  `action_to_verified_us` measures a successful action through its separate lab
  oracle call. Both use nearest-rank p50 and p95 in microseconds with sample
  count `n`. These include local transport and verification work and exclude
  process startup. They describe the synthetic workload only.
- `reply_bytes` counts reply frames including delimiters and MCP initialization
  for completed cases. `trace_bytes` measures the complete projected export
  including its final newline. The default run writes only summary JSON.

## Optional trace

After building the transports, explicitly redirect the synthetic export and
review it without launching any transport.

```sh
python3 tools/fixture-qa/run.py --trace > target/fixture.json
python3 tools/fixture-qa/review.py < target/fixture.json
```

The summary goes to stderr during export. A complete run emits only the fixed
scenario and transport labels, intent, status and outcome, bounded timings,
and the lab's before/after state and input count. The lab oracle reads the
actual fixture separately from the action receipt. No session identifiers,
screens, text payloads or child diagnostics are exported. The standalone
reader accepts one complete synthetic timeline on stdin within five seconds
and 64 KiB. It validates the full schema before rendering any step. Review
does not open a session, contact a model or dispatch any action.

The [OpenAI CUA sample](https://github.com/openai/openai-cua-sample-app)
informed fresh lab resets. [Playwright Trace Viewer](https://github.com/microsoft/playwright/blob/main/docs/src/trace-viewer.md)
informed offline before/action/after review. Both are design references only.
No source or runtime dependencies from either project are included.
