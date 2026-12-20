import asyncio
import io
import json
import sys
import os
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest.mock import AsyncMock, patch

import review
import run


def state(token, checked):
    return dict(status="ok", observation=dict(
        snapshot_id=token, checked=checked, element_id="notifications"))


def synthetic(transport, scenario):
    step = review.expected(transport, scenario)
    step.update({key: 100 for key in review.timing_keys(scenario)})
    return step, 123


class ReportTests(unittest.TestCase):
    def capture(self, *args, fixture=synthetic):
        out, err = io.StringIO(), io.StringIO()
        with patch("run.run_case", side_effect=fixture), redirect_stdout(out), redirect_stderr(err):
            code = run.main(args)
        return code, out.getvalue(), err.getvalue()

    def test_default_has_only_metrics(self):
        code, out, err = self.capture()
        self.assertEqual((code, err), (0, ""))
        summary = json.loads(out)
        self.assertNotIn("steps", summary)
        for row in summary["transports"].values():
            self.assertEqual((row["passed"], row["failed"], row["skipped"]), (29, 0, 0))
            self.assertEqual(row["counts"], {"pass": 20, "deny": 8, "error": 1})
            self.assertEqual(row["action_to_verified_us"], dict(n=20, p50=100, p95=100))
            self.assertEqual(row["observation_us"]["n"], 24)
        self.assertEqual(run.percentiles(range(1, 21)), dict(n=20, p50=10, p95=19))

    def test_missing_and_failing_routes_never_export(self):
        def incomplete(transport, scenario):
            if transport == "api":
                raise FileNotFoundError
            if transport == "cli":
                raise ValueError("secret child diagnostic")
            return synthetic(transport, scenario)
        code, out, err = self.capture("--trace", fixture=incomplete)
        self.assertEqual((code, out), (1, ""))
        self.assertNotIn("secret", err)
        rows = json.loads(err)["transports"]
        self.assertEqual(rows["api"]["skipped"], 29)
        self.assertIsNone(rows["api"]["rates"]["pass"])
        self.assertEqual(rows["cli"]["failed"], 1)
        self.assertEqual(rows["mcp"]["passed"], 29)

    def test_offline_render_never_launches_commands(self):
        code, out, err = self.capture("--trace")
        self.assertEqual(code, 0)
        self.assertEqual(len((out.strip() + os.linesep).encode()), json.loads(err)["trace_bytes"])
        with patch("subprocess.Popen") as launch, patch("socket.socket") as network:
            rows = list(review.timeline(out.encode()))
            self.assertEqual(len(rows), 87)
            self.assertIn("off -> toggle", rows[0])
            self.assertIn("timed_out unknown (oracle inputs 1)", rows[5])
            launch.assert_not_called()
            network.assert_not_called()

    def test_invalid_trace_rejected_before_first_line(self):
        _, out, _ = self.capture("--trace")
        for invalid in ({"text": "secret"}, {"intent": "execute"},
                        {"inputs": True}, {"observation_us": -1}):
            trace = json.loads(out)
            trace["steps"][-1].update(invalid)
            with self.assertRaises(ValueError):
                next(review.timeline(review.encode(trace).encode()))
        for raw in (b"x" * (review.LIMIT + 1), b'{"steps":[],"steps":[]}'):
            with self.assertRaises(ValueError):
                next(review.timeline(raw))

    def test_cli_never_accepts_paths_or_executables(self):
        for args in (["--trace=file"], ["--", "custom-command"], ["--path", "receipt.json"]):
            with self.assertRaises(SystemExit), redirect_stderr(io.StringIO()), patch("run.run") as start:
                try:
                    run.main(args)
                finally:
                    start.assert_not_called()


class WorkloadTests(unittest.IsolatedAsyncioTestCase):
    async def test_applied_action_requires_independent_oracle_and_fresh_ref(self):
        off = dict(status="ok", inputs=0, checked=False)
        on = dict(status="ok", inputs=1, checked=True)
        opening = dict(status="ok", session_id="secret")
        for oracle, token in [(off, "S2"), (on, "S1"), (dict(on, inputs=2), "S2")]:
            receipt = dict(**state(token, True), request_id="r1", outcome="applied")
            call = AsyncMock(side_effect=[off, opening, state("S1", False), receipt, oracle])
            with self.assertRaises(ValueError):
                await run.exercise(call, "api", "approved")

    async def test_timeout_readback_does_not_replay(self):
        on = dict(status="ok", inputs=1, checked=True)
        call = AsyncMock(side_effect=[
            dict(status="ok", inputs=0, checked=False), dict(status="ok", session_id="secret"),
            state("S1", False), dict(request_id="r1", status="timed_out", outcome="unknown"),
            on, state("S2", True), dict(status="ok"), on,
        ])
        step = await run.exercise(call, "cli", "timeout")
        self.assertEqual(sum(c.args == ("act",) for c in call.await_args_list), 1)
        self.assertNotIn("secret", review.encode(step))
        self.assertEqual((step["outcome"], step["after"]), ("unknown", True))

    async def test_mcp_checks_text_and_error_flag(self):
        client = run.Client(None, True)
        for text, flag in [('{"status":"ok"}', True), ('{"status":"denied"}', False)]:
            client.rpc = AsyncMock(return_value=dict(structuredContent=dict(status="denied"),
                                   isError=flag, content=[dict(type="text", text=text)]))
            with self.assertRaises(ValueError):
                await client("open")

    async def test_stall_and_invalid_stdout_are_bounded(self):
        for code, error in [
            ("import time; time.sleep(30)", asyncio.TimeoutError),
            ("print('x'*70000)", ValueError),
            ("print('diagnostic')", ValueError),
        ]:
            with patch("run.command", return_value=[sys.executable, "-c", code]), \
                 patch("run.TIMEOUT", 0.5), self.assertRaises(error):
                await asyncio.wait_for(run.run_case("api", "approved"), 3)


class DescriptorTests(unittest.TestCase):
    def test_only_live_stdio_without_internet_sockets(self):
        from defaults import verify_descriptors
        pipes = "p42\nfcwd\ntDIR\nf0\ntPIPE\nf1\ntPIPE\n"
        verify_descriptors(42, pipes)
        for bad in ("", "p42\n", pipes.replace("p42", "p7"), pipes.replace("f1", "f5"),
                    pipes + "f3\ntIPv4\n", pipes + "f5\ntIPv6\n", pipes + "p17\n", pipes + "f8\n"):
            with self.assertRaises(ValueError):
                verify_descriptors(42, bad)


if __name__ == "__main__":
    unittest.main()
