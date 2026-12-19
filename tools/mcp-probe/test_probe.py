import json
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

from probe import ProbeError, VERSION, run_probe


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

    def test_cli_reads_expected_json(self):
        with tempfile.TemporaryDirectory() as path:
            expected = Path(path) / "caps.json"
            expected.write_text(json.dumps(CAPABILITIES), encoding="utf-8")
            result = subprocess.run(
                [sys.executable, str(Path(__file__).with_name("probe.py")),
                 "--expect-json", str(expected), "--", *self.command("ok")],
                capture_output=True, check=True, timeout=5,
            )
        self.assertEqual(json.loads(result.stdout), CAPABILITIES)
        self.assertFalse(result.stderr)


if __name__ == "__main__":
    unittest.main()
