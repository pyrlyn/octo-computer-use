#!/usr/bin/env bash
# Run from the workspace root on macOS/Linux after building octo-ffi and octo-mcp.
set -euo pipefail
cc -std=c11 -Wall -Werror -Icrates/ffi/include crates/ffi/tests/smoke.c \
    target/debug/libocto_ffi.a -ldl -lpthread -lm -o target/debug/abi-smoke
target/debug/abi-smoke | python3 tools/mcp-probe/probe.py --expect-stdin
