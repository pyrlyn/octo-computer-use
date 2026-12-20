"""Read an Octo synthetic trace on stdin. No execution or live backend."""

import json
import os
import queue
import sys
import threading
from typing import NamedTuple


class Case(NamedTuple):
    intent: str
    status: str
    outcome: str | None = None


CASES = {
    "approved": Case("toggle", "ok", "applied"),
    "disabled": Case("open", "disabled"),
    "observe-only": Case("toggle", "approval_required", "not_applied"),
    "denied": Case("toggle", "denied", "not_applied"),
    "missing-permission": Case("observe", "permission_required"),
    "timeout": Case("toggle", "timed_out", "unknown"),
    "revoked": Case("open", "denied"),
    "wrong-app": Case("open", "target_changed"),
    "wrong-window": Case("open", "target_changed"),
    "stale": Case("toggle", "stale_snapshot", "not_applied"),
}
TRANSPORTS = ("api", "cli", "mcp")
WORKLOAD = list(CASES) + ["approved"] * 19
FORMAT = "octo.synthetic.v1"
LIMIT = 64 * 1024


def encode(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True, allow_nan=False)


def expected(transport, scenario):
    intent, status, outcome = CASES[scenario]
    changed = scenario in ("approved", "timeout")
    return dict(transport=transport, scenario=scenario, intent=intent, status=status,
                outcome=outcome, before=False, after=changed, inputs=int(changed))


def timing_keys(scenario):
    if CASES[scenario].intent == "toggle":
        yield "observation_us"
    if scenario == "approved":
        yield "action_to_verified_us"


def unique_object(items):
    obj = dict(items)
    if len(obj) != len(items):
        raise ValueError
    return obj


def timeline(raw):
    if len(raw) > LIMIT:
        raise ValueError
    trace = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object)
    # Validate the complete projection before rendering. No untrusted text,
    # action payloads, session identifiers or terminal escapes reach stdout.
    if not isinstance(trace, dict) or set(trace) != {"format", "steps"} or trace["format"] != FORMAT:
        raise ValueError
    steps = trace["steps"]
    if not isinstance(steps, list) or len(steps) != len(TRANSPORTS) * len(WORKLOAD):
        raise ValueError
    order = [(t, s) for t in TRANSPORTS for s in WORKLOAD]
    for step, (transport, scenario) in zip(steps, order):
        if not isinstance(step, dict):
            raise ValueError
        fixed = expected(transport, scenario)
        for key in timing_keys(scenario):
            value = step.get(key)
            if type(value) is not int or not 0 <= value <= 5_000_000:
                raise ValueError
            fixed[key] = value
        if encode(step) != encode(fixed):
            raise ValueError
    for i, step in enumerate(steps, 1):
        state = ("off", "on")
        verified = step.get("action_to_verified_us")
        duration = f" verified in {verified} us" if verified is not None else ""
        yield (f"{i:02} {step['transport']:<3} {step['scenario']:<19} "
               f"{state[step['before']]} -> {step['intent']:<7} -> {state[step['after']]:<3} "
               f"{step['status']} {step['outcome'] or '-'} (oracle inputs {step['inputs']}){duration}")


def stdin_bytes():
    # Bound pipes that stay open after sending a short or partial document.
    result = queue.Queue(maxsize=1)

    def read():
        data = bytearray()
        try:
            while len(data) <= LIMIT:
                chunk = os.read(0, LIMIT + 1 - len(data))
                if not chunk:
                    break
                data.extend(chunk)
            result.put(data)
        except OSError:
            result.put(b"")

    threading.Thread(target=read, daemon=True).start()
    return result.get(timeout=5)


if __name__ == "__main__":
    if len(sys.argv) != 1:
        sys.exit("usage: review.py < synthetic.json")
    try:
        print("\n".join(timeline(stdin_bytes())))
    except (ValueError, RecursionError, queue.Empty):
        sys.exit("Invalid, incomplete or oversized synthetic trace")
