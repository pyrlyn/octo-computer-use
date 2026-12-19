import json
import sys
import time
import io
import unittest
from contextlib import redirect_stderr, redirect_stdout
from types import SimpleNamespace
from unittest.mock import patch

from probe import MAX_EXPECTED_BYTES, ProbeError, VERSION, _read_expected, main, run_probe


CAPABILITIES = {"abi_version": 1, "adapters": [], "live_input": False}
FIXTURE = r"""
import json, os, sys, time
case = sys.argv[1]
expected = ["initialize", "notifications/initialized", "tools/list", "tools/call"]
for method in expected:
    request = json.loads(sys.stdin.readline())
    assert request["method"] == method, (request, method)
    assert request["jsonrpc"] == "2.0"
    if method == "notifications/initialized":
        assert "id" not in request
        continue
    if method == "initialize":
        if case == "stall":
            time.sleep(30)
        if case == "stdout-log":
            print("not JSON", flush=True)
            break
        if case == "oversize":
            print("x" * (300 * 1024), flush=True)
            break
        result = {"protocolVersion": request["params"]["protocolVersion"],
                  "capabilities": {"tools": {}}}
        if case == "protocol":
            result["protocolVersion"] = "1900-01-01"
    elif method == "tools/list":
        result = {"tools": [{"name": "octo_act"}]}
        if case != "missing-tool":
            result["tools"].append({"name": "octo_capabilities"})
    else:
        assert request["params"] == {"name": "octo_capabilities", "arguments": {}}
        fields = {"abi_version": 1, "adapters": [], "live_input": False}
        if case == "field-type":
            fields["abi_version"] = True
        result = {"content": [], "structuredContent": fields}
        if case == "missing-structured":
            del result["structuredContent"]
        if case == "tool-error":
            result["isError"] = True
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
if case == "exit-error":
    sys.exit(2)
if case == "no-clean-exit":
    time.sleep(30)
assert not sys.stdin.read()  # No further operations were attempted.
"""


class ProbeTests(unittest.TestCase):
    def command(self, case):
        return [sys.executable, "-u", "-c", FIXTURE, case]

    def test_handshake_and_positive_exact_parity(self):
        self.assertEqual(VERSION, "2025-11-25")
        self.assertEqual(run_probe(self.command("ok"), 2, CAPABILITIES), CAPABILITIES)

    def test_negatives(self):
        for case, error in {
            "stdout-log": "invalid UTF-8 JSON",
            "oversize": "oversized",
            "protocol": "unsupported MCP protocol",
            "missing-tool": "does not advertise octo_capabilities",
            "missing-structured": "did not return structuredContent",
            "field-type": "invalid Octo capability fields",
            "tool-error": "reported an error",
            "exit-error": "did not exit cleanly",
            "no-clean-exit": "did not exit cleanly",
        }.items():
            with self.subTest(case=case), self.assertRaisesRegex(ProbeError, error):
                run_probe(self.command(case), 3)

    def test_deadline_and_cleanup(self):
        started = time.monotonic()
        with self.assertRaisesRegex(ProbeError, "timeout waiting for initialize"):
            run_probe(self.command("stall"), 0.2)
        self.assertLess(time.monotonic() - started, 2)

    def test_parity_disagreement(self):
        with self.assertRaisesRegex(ProbeError, "differ"):
            run_probe(self.command("ok"), 2, {**CAPABILITIES, "live_input": True})

    def test_cli_reads_expected_json_from_stdin(self):
        fake_input = SimpleNamespace(buffer=io.BytesIO(json.dumps(CAPABILITIES).encode()))
        output = io.StringIO()
        with patch("probe._workspace_server", return_value=self.command("ok")), patch(
            "probe.sys.stdin", fake_input
        ), redirect_stdout(output):
            self.assertEqual(main(["--expect-stdin"]), 0)
        self.assertEqual(json.loads(output.getvalue()), CAPABILITIES)

    def test_cli_does_not_accept_paths_or_commands(self):
        for args in [["--expect-json", "caps.json"], ["--", "custom-server"]]:
            with self.subTest(args=args), patch("probe.run_probe") as launch, redirect_stderr(
                io.StringIO()
            ), self.assertRaises(SystemExit):
                main(args)
            launch.assert_not_called()

    def test_expected_input_must_be_bounded_json_object(self):
        with self.assertRaisesRegex(ProbeError, "input limit"):
            _read_expected(io.BytesIO(b" " * (MAX_EXPECTED_BYTES + 1)))
        with self.assertRaisesRegex(ProbeError, "JSON object"):
            _read_expected(io.BytesIO(b"[]"))


if __name__ == "__main__":
    unittest.main()
