#!/usr/bin/env bash
# Run from the workspace root on macOS/Linux after building the host CLI.
set -euo pipefail
cli=apps/cli/build/bin/host/debugExecutable/octo.kexe
bash tools/mcp-probe/abi.sh
"$cli" doctor --json | python3 tools/mcp-probe/probe.py --expect-stdin
for option in --size=5x2 --snapshot= --size=1x0 --size=100000x1; do
    args=(inspect "$option")
    if [[ "$option" == --size=1* ]]; then args+=(--snapshot=target/debug/invalid.svg); fi
    result=$("$cli" "${args[@]}") && exit 1
    [[ $? == 2 && "$result" == '{"error":"INVALID_ARGUMENTS"}' ]]
done
