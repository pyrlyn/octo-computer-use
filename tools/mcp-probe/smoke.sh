#!/usr/bin/env bash
# Run from the workspace root on macOS/Linux after building the host CLI.
set -euo pipefail
cli=apps/cli/build/bin/host/debugExecutable/octo.kexe
cc -std=c11 -Wall -Werror -Icrates/ffi/include crates/ffi/tests/smoke.c \
    target/debug/libocto_ffi.a -ldl -lpthread -lm -o target/debug/abi-smoke
target/debug/abi-smoke | python3 tools/mcp-probe/probe.py --expect-stdin
"$cli" doctor --json | python3 tools/mcp-probe/probe.py --expect-stdin
for option in --size=5x2 --snapshot= --size=1x0 --size=100000x1; do
    args=(inspect "$option")
    if [[ "$option" == --size=1* ]]; then args+=(--snapshot=target/debug/invalid.svg); fi
    result=$("$cli" "${args[@]}") && exit 1
    [[ $? == 2 && "$result" == '{"error":"INVALID_ARGUMENTS"}' ]]
done
