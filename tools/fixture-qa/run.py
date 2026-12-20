"""Run a fixed synthetic session workload via Rust, Kotlin/Native and MCP."""

import argparse
import asyncio
import json
import math
import os
import sys
import time
from contextlib import asynccontextmanager, suppress
from pathlib import Path

from review import CASES, FORMAT, LIMIT, TRANSPORTS, WORKLOAD, encode, expected, unique_object

ROOT = Path(__file__).resolve().parents[2]
EXE = ".exe" if sys.platform == "win32" else ""
BINARIES = {
    "api": ROOT / "target/debug/examples" / ("lab" + EXE),
    "cli": ROOT / "apps/cli/build/bin/host/debugExecutable" / ("octo" + (EXE or ".kexe")),
    "mcp": ROOT / "target/debug" / ("octo-mcp" + EXE),
}
VERSION = "2025-11-25"
TIMEOUT = 5


def require(condition):
    if not condition:
        raise ValueError("unexpected fixture result")


def command(transport, scenario):
    binary = BINARIES[transport]
    if not binary.is_file():
        raise FileNotFoundError
    require(binary.resolve(strict=True) == binary)
    require(scenario in CASES)
    mode = "approved" if scenario in ("wrong-app", "wrong-window", "stale") else scenario
    args = ["session", "--json"] if transport == "cli" else []
    return [str(binary), *args, "--fixture=" + mode]


class Client:
    def __init__(self, child, mcp):
        self.child = child
        self.mcp = mcp
        self.sequence = 0
        self.reply_bytes = 0

    async def exchange(self, message, notify=False):
        frame = (encode(message) + "\n").encode()
        require(len(frame) <= LIMIT)
        self.child.stdin.write(frame)
        await self.child.stdin.drain()
        if notify:
            return
        raw = await self.child.stdout.readline()
        require(len(raw) <= LIMIT and raw.endswith(b"\n"))
        self.reply_bytes += len(raw)
        value = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object)
        require(isinstance(value, dict))
        return value

    async def rpc(self, method, params):
        self.sequence += 1
        answer = await self.exchange(dict(jsonrpc="2.0", id=self.sequence, method=method, params=params))
        require(answer.get("jsonrpc") == "2.0" and type(answer.get("id")) is int
                and answer["id"] == self.sequence and "error" not in answer
                and isinstance(answer.get("result"), dict))
        return answer["result"]

    async def initialize(self, fixture=True):
        info = await self.rpc("initialize", {
            "protocolVersion": VERSION, "capabilities": {},
            "clientInfo": {"name": "octo-fixture-qa", "version": "1"},
        })
        require(info["protocolVersion"] == VERSION and "tools" in info["capabilities"])
        await self.exchange(dict(jsonrpc="2.0", method="notifications/initialized"), notify=True)
        listing = await self.rpc("tools/list", {})
        names = [tool["name"] for tool in listing["tools"]]
        require("octo_session" in names if fixture else names == ["octo_capabilities"])

    async def __call__(self, op, **fields):
        envelope = dict(version=1, request=dict(op=op, **fields))
        if not self.mcp:
            return await self.exchange(envelope)
        result = await self.rpc("tools/call", dict(name="octo_session", arguments=envelope))
        value = result["structuredContent"]
        require(result.get("isError", False) is (value["status"] != "ok"))
        content, = result["content"]
        plain = json.loads(content["text"], object_pairs_hook=unique_object)
        require(content["type"] == "text" and encode(plain) == encode(value))
        return value


def observation(reply, checked):
    require(reply["status"] == "ok")
    if "outcome" not in reply:
        require(set(reply) == {"status", "observation"})
    view = reply["observation"]
    token = view["snapshot_id"]
    require(isinstance(token, str) and 0 < len(token) <= 128)
    require(view == {"element_id": "notifications", "checked": checked, "snapshot_id": token}
            and view["checked"] is checked)
    return token


def elapsed(start):
    return (time.monotonic_ns() - start) // 1000


async def exercise(call, transport, scenario):
    case = CASES[scenario]
    initial = await call("oracle")
    require(encode(initial) == encode(dict(status="ok", inputs=0, checked=False)))
    target = dict(app="octo.fixture", window="settings")
    if scenario in ("wrong-app", "wrong-window"):
        target[scenario.removeprefix("wrong-")] = "other"
    reply = await call("open", target=target)
    session = None
    timings = {}
    if case.intent != "open":
        session = reply["session_id"]
        require(reply == dict(status="ok", session_id=session)
                and isinstance(session, str) and 0 < len(session) <= 128)
        start = time.monotonic_ns()
        reply = await call("observe", session_id=session)
        if case.intent == "toggle":
            timings["observation_us"] = elapsed(start)
            snapshot = observation(reply, False)
            seen = {snapshot}
            if scenario == "stale":
                newer = await call("observe", session_id=session)
                seen.add(observation(newer, False))
                require(len(seen) == 2)
            action = dict(session_id=session, request_id="r1", snapshot_id=snapshot,
                          element_id="notifications")
            start = time.monotonic_ns()
            reply = await call("act", **action)
            require(reply["request_id"] == "r1")
    oracle = await call("oracle")
    require(oracle["status"] == "ok")
    require(set(oracle) == {"status", "checked", "inputs"})
    step = dict(transport=transport, scenario=scenario, intent=case.intent,
                status=reply["status"], outcome=reply.get("outcome"),
                before=initial["checked"], after=oracle["checked"], inputs=oracle["inputs"])
    require(encode(step) == encode(expected(transport, scenario)))
    if scenario == "approved":
        timings["action_to_verified_us"] = elapsed(start)
        require(set(reply) == {"status", "request_id", "outcome", "observation"})
        seen.add(observation(reply, True))
        require(len(seen) == 2)
        # Only a known success exercises the cached receipt. Unknown delivery
        # is followed by a fresh observation without another action.
        require(encode(await call("act", **action)) == encode(reply))
    else:
        fields = {"status", "request_id", "outcome"} if case.intent == "toggle" else {"status"}
        require(set(reply) == fields)
    if case.intent == "toggle":
        fresh = await call("observe", session_id=session)
        require(observation(fresh, step["after"]) not in seen)
    if session:
        require(await call("close", session_id=session) == {"status": "ok"})
    require(encode(await call("oracle")) == encode(oracle))
    return {**step, **timings}


async def transaction(client, transport, scenario):
    if client.mcp:
        await client.initialize()
    step = await exercise(client, transport, scenario)
    child = client.child
    child.stdin.close()
    require(await child.stdout.read(1) == b"" and await child.wait() == 0)
    return step, client.reply_bytes


@asynccontextmanager
async def session_client(transport, scenario, *, defaults=False):
    args = command(transport, scenario)
    if defaults and transport != "api":
        # Only the Rust lab requires an explicit scenario at startup.
        require(args.pop() == "--fixture=disabled")
    child = await asyncio.create_subprocess_exec(
        *args, stdin=asyncio.subprocess.PIPE,
        stdout=asyncio.subprocess.PIPE, stderr=asyncio.subprocess.DEVNULL, limit=LIMIT,
    )
    try:
        yield Client(child, transport == "mcp")
    finally:
        if child.returncode is None:
            with suppress(ProcessLookupError):
                child.kill()
            await asyncio.wait_for(child.wait(), 1)


async def run_case(transport, scenario):
    async with session_client(transport, scenario) as client:
        return await asyncio.wait_for(transaction(client, transport, scenario), TIMEOUT)


def percentiles(samples):
    ordered = sorted(samples)
    return {f"p{p}": ordered[math.ceil(len(ordered)*p/100) - 1] if ordered else None
            for p in (50, 95)} | {"n": len(ordered)}


def report(steps, failed, total_bytes):
    passed = len(steps)
    counts = {"pass": 0, "deny": 0, "error": int(failed is not None)}
    for step in steps:
        key = {"ok": "pass", "timed_out": "error"}.get(step["status"], "deny")
        counts[key] += 1
    ran = sum(counts.values())
    summary = dict(passed=passed, failed=int(failed is not None), skipped=len(WORKLOAD)-ran,
                   failure=failed, reply_bytes=total_bytes, counts=counts,
                   rates={k: round(n/ran, 4) if ran else None for k, n in counts.items()})
    for key in ("observation_us", "action_to_verified_us"):
        summary[key] = percentiles(s[key] for s in steps if key in s)
    return summary


async def run():
    summaries = {}
    trace = {"format": FORMAT, "steps": []}
    for transport in TRANSPORTS:
        steps, failed, total_bytes = [], None, 0
        for scenario in WORKLOAD:
            try:
                step, size = await run_case(transport, scenario)
            except FileNotFoundError:
                break
            except (asyncio.TimeoutError, OSError, ValueError, TypeError, KeyError,
                    IndexError, RecursionError):
                # Do not include any exception text, child payload or stderr.
                failed = scenario
                break
            steps.append(step)
            total_bytes += size
        summaries[transport] = report(steps, failed, total_bytes)
        trace["steps"].extend(steps)
    return summaries, encode(trace)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--trace", action="store_true", help="emit the synthetic timeline on stdout")
    args = parser.parse_args(argv)
    summaries, trace = asyncio.run(run())
    ok = all(s["passed"] == len(WORKLOAD) for s in summaries.values())
    size = len((trace + os.linesep).encode())
    print(encode(dict(transports=summaries, trace_bytes=size if ok else None)),
          file=sys.stderr if args.trace else sys.stdout)
    if args.trace and ok:
        print(trace)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
