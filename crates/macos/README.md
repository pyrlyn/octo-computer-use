# Synthetic guest acceptance (pending)

Build only with `swiftc crates/macos/fixture/main.swift -o target/fixture`.
The test host must be inside an explicitly approved, isolated, unlocked Apple
Silicon guest. Supply a tracked child PID and a revocable guest, child and
unlock predicate to `ax::Guest::session`. No CLI or MCP binding is provided.
Grant view separately from the one foreground toggle. Do not authorize a
process by its displayed name. Never grant permissions or select focus in code.

Observe the Settings window and its notifications checkbox. Use the returned
snapshot for one action, then require both changed AX state and exactly one
`settings on` line from the fixture. Other must remain off. Stop on uncertainty.
Repeat from reset with Other focused, Settings replaced, AX revoked, a hung
provider and expired snapshots. Require zero input for pre-dispatch failures.
The view currently expects a direct checkbox child. Check the real tree in
the guest before expanding the binding. 1×/2× tests cover preview math only.
