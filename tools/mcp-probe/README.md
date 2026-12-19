# Octo MCP probe

A deterministic Python 3.10+ stdlib test client. It runs an explicitly supplied
local child command over MCP stdio and calls only the read-only
`octo_capabilities` tool. No model, network transport, shell or UI is needed.

```text
python3 probe.py --timeout 5 --expect-json capabilities.json -- /path/to/local-octo-mcp
python3 -m unittest -v
```

`capabilities.json` is optional; use the output from the ABI smoke executable or
`octo doctor --json` to check parity. Successful output is one JSON object.
Handshake, schema, parity, timeout and shutdown failures exit nonzero. No
diagnostics from the child are mirrored into the receipt.

The tests run synthetic stdio servers; passing them does not prove that Octo's
real MCP integration is available, nor that native desktop input works.
