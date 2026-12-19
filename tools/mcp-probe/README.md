# Octo MCP probe

A deterministic Python 3.10+ stdlib test client. The CLI launches the workspace's
standard debug build of Octo over stdio and calls only `octo_capabilities`. No
arbitrary executable names or comparison file paths are accepted from callers.
No model, network transport, shell launched by the probe, or UI is needed.

From the repository root:

```sh
cargo build --locked -p octo-mcp
python3 tools/mcp-probe/probe.py
octo doctor --json | python3 tools/mcp-probe/probe.py --expect-stdin
```

Build without overriding Cargo's target directory for this command. With
`--expect-stdin`, pass one JSON object followed by EOF (maximum 64 KiB). On
success stdout contains one JSON object. Handshake, schema, parity, timeout and
shutdown failures exit nonzero. Child diagnostics are not copied into stdout.

The unit tests run synthetic servers via the internal test API; production CLI
arguments cannot select those executables. Run them with `moon run mcp-probe:test`.
