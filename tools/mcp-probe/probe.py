"""Check the workspace Octo MCP binary without a model or desktop actions."""

import argparse
import json
import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path


VERSION = "2025-11-25"
TOOL = "octo_capabilities"
MAX_LINE = 256 * 1024
MAX_EXPECTED_BYTES = 64 * 1024


class ProbeError(Exception):
    pass


def _reader(stream, messages):
    def push(value):
        try:
            messages.put_nowait(value)
            return True
        except queue.Full:
            try:
                messages.get_nowait()
            except queue.Empty:
                pass
            messages.put_nowait(ProbeError("too many MCP frames queued"))
            return False

    try:
        while line := stream.readline(MAX_LINE + 1):
            if len(line) > MAX_LINE or not line.endswith(b"\n"):
                push(ProbeError("oversized or unterminated MCP frame"))
                return
            try:
                if not push(json.loads(line.decode("utf-8"))):
                    return
            except (ValueError, RecursionError):
                push(ProbeError("invalid UTF-8 JSON on MCP stdout"))
                return
        push(None)
    except OSError:
        push(ProbeError("could not read MCP stdout"))


def _request(proc, messages, method, params, ident, deadline):
    payload = {"jsonrpc": "2.0", "method": method, "params": params}
    if ident is not None:
        payload["id"] = ident
    try:
        proc.stdin.write((json.dumps(payload) + "\n").encode("utf-8"))
        proc.stdin.flush()
    except OSError as exc:
        raise ProbeError(f"MCP process closed stdin at {method}") from exc
    if ident is None:
        return None

    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise ProbeError(f"timeout waiting for {method}")
        try:
            response = messages.get(timeout=remaining)
        except queue.Empty as exc:
            raise ProbeError(f"timeout waiting for {method}") from exc
        if response is None:
            raise ProbeError("MCP process closed stdout")
        if isinstance(response, ProbeError):
            raise response
        if not isinstance(response, dict) or response.get("jsonrpc") != "2.0":
            raise ProbeError(f"invalid JSON-RPC message at {method}")
        # A server may emit notifications. This probe exposes no client
        # capabilities and declines unexpected server requests or responses.
        if isinstance(response.get("method"), str) and not {"id","error","result"} & response.keys():
            continue
        if type(response.get("id")) is not int or response["id"] != ident:
            raise ProbeError(f"unexpected JSON-RPC message at {method}")
        if "error" in response:
            raise ProbeError(f"JSON-RPC error at {method}")
        if not isinstance(response.get("result"), dict):
            raise ProbeError(f"missing object result at {method}")
        return response["result"]


def _shutdown(proc):
    try:
        proc.stdin.close()
    except OSError:
        pass
    try:
        return proc.wait(timeout=0.25)
    except subprocess.TimeoutExpired:
        proc.terminate()
    try:
        proc.wait(timeout=0.5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=0.5)
    return None


def _capabilities(result, expected):
    if result.get("isError", False) is not False:
        raise ProbeError("octo_capabilities reported an error")
    value = result.get("structuredContent")
    if not isinstance(value, dict):
        raise ProbeError("octo_capabilities did not return structuredContent")
    if (
        type(value.get("abi_version")) is not int
        or value["abi_version"] <= 0
        or not isinstance(value.get("adapters"), list)
        or type(value.get("live_input")) is not bool
    ):
        raise ProbeError("invalid Octo capability fields")
    content = result.get("content")
    if not (isinstance(content, list) and len(content) == 1
            and isinstance(content[0], dict) and content[0].get("type") == "text"
            and isinstance(content[0].get("text"), str)):
        raise ProbeError("expected one MCP text result")
    try:
        plain = json.loads(content[0]["text"])
    except (ValueError, RecursionError) as exc:
        raise ProbeError("invalid MCP text JSON") from exc
    if json.dumps(plain, sort_keys=True) != json.dumps(value, sort_keys=True):
        raise ProbeError("MCP text and structuredContent differ")
    if expected is not None and json.dumps(value, sort_keys=True) != json.dumps(
        expected, sort_keys=True
    ):
        raise ProbeError("MCP capabilities differ from the expected API/CLI result")
    return value


def run_probe(command, timeout, expected=None):
    if not command:
        raise ProbeError("missing workspace MCP process")
    deadline = time.monotonic() + timeout
    try:
        proc = subprocess.Popen(
            command, shell=False, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
    except OSError as exc:
        raise ProbeError("could not launch the supplied MCP process") from exc
    with proc.stdout:
        # The total transaction deadline bounds waiting when a fixture stalls.
        # Read only one bounded frame at a time; stop if a child floods stdout.
        messages = queue.Queue(maxsize=128)
        reader = threading.Thread(target=_reader, args=(proc.stdout, messages), daemon=True)
        reader.start()
        try:
            def request(method, params, ident):
                return _request(proc, messages, method, params, ident, deadline)

            initialized = request("initialize", {
                "protocolVersion": VERSION,
                "capabilities": {},
                "clientInfo": {"name": "octo-mcp-probe", "version": "0.1.0"},
            }, 1)
            if initialized.get("protocolVersion") != VERSION:
                raise ProbeError("unsupported MCP protocol version")
            if not isinstance(initialized.get("capabilities"), dict) or not isinstance(
                initialized["capabilities"].get("tools"), dict
            ):
                raise ProbeError("server does not advertise MCP tools")
            request("notifications/initialized", {}, None)
            listed = request("tools/list", {}, 2)
            tools = listed.get("tools")
            if not isinstance(tools, list) or not any(
                isinstance(item, dict) and item.get("name") == TOOL for item in tools
            ):
                raise ProbeError("tools/list does not advertise octo_capabilities")
            value = _capabilities(request("tools/call", {
                "name": TOOL, "arguments": {},
            }, 3), expected)
        finally:
            exit_code = _shutdown(proc)
        reader.join(timeout=0.5)
    if exit_code != 0:
        raise ProbeError("MCP process did not exit cleanly after stdin closed")
    if reader.is_alive() or messages.empty() or messages.get_nowait() is not None:
        raise ProbeError("unexpected trailing MCP stdout")
    return value


def _workspace_server():
    root = Path(__file__).resolve().parents[2]
    binary = root / "target" / "debug" / ("octo-mcp.exe" if sys.platform == "win32" else "octo-mcp")
    try:
        resolved = binary.resolve(strict=True)
    except OSError as exc:
        raise ProbeError("build the workspace server first: cargo build --locked -p octo-mcp") from exc
    if resolved != binary or not resolved.is_file():
        raise ProbeError("expected a regular Octo MCP binary at the workspace build location")
    return [str(resolved)]


def _read_expected(read, timeout):
    # Use unbuffered reads so an open pipe cannot hold a Python stream lock
    # during interpreter shutdown when the deadline expires.
    result = queue.Queue(maxsize=1)

    def collect():
        raw = bytearray()
        try:
            while len(raw) <= MAX_EXPECTED_BYTES:
                chunk = read(MAX_EXPECTED_BYTES + 1 - len(raw))
                if not chunk:
                    break
                raw.extend(chunk)
            result.put(raw)
        except OSError as exc:
            result.put(exc)

    threading.Thread(target=collect, daemon=True).start()
    try:
        raw = result.get(timeout=timeout)
    except queue.Empty as exc:
        raise ProbeError("timeout waiting for expected JSON and EOF") from exc
    if isinstance(raw, OSError):
        raise raw
    if len(raw) > MAX_EXPECTED_BYTES:
        raise ProbeError("expected capabilities exceeded the input limit")
    expected = json.loads(raw.decode("utf-8"))
    if not isinstance(expected, dict):
        raise ProbeError("expected capabilities must be a JSON object")
    return expected


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--timeout", type=float, default=5.0)
    parser.add_argument("--expect-stdin", action="store_true", help="compare with a capabilities JSON object on stdin")
    opts = parser.parse_args(argv)
    if not 0 < opts.timeout <= 60:
        parser.error("--timeout must be greater than zero and at most 60 seconds")
    try:
        deadline = time.monotonic() + opts.timeout
        expected = _read_expected(lambda n: os.read(0, n), opts.timeout) if opts.expect_stdin else None
        command = _workspace_server()
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise ProbeError("timeout before MCP launch")
        result = run_probe(command, remaining, expected)
    except (ProbeError, OSError, ValueError, RecursionError) as exc:
        print(f"probe: {exc}", file=sys.stderr)
        return 1
    print(json.dumps(result, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
