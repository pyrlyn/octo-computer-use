"""Check the default macOS processes after a real stdio round trip."""

import asyncio
import subprocess
import sys

from run import TIMEOUT, require, session_client


def verify_descriptors(pid, fields):
    # Require evidence for both ends of the protocol before interpreting
    # missing network entries. lsof receives only the child PID and emits
    # descriptor types, never file names or addresses.
    records = fields.splitlines()
    require(records[:1] == [f"p{pid}"])
    require(len(records) % 2 == 1)
    pairs = list(zip(records[1::2], records[2::2], strict=True))
    require(all(fd.startswith("f") and kind.startswith("t") for fd, kind in pairs))
    require(("f0", "tPIPE") in pairs and ("f1", "tPIPE") in pairs)
    require(not any(field in ("tIPv4", "tIPv6", "tINET") for field in records))


async def probe(client):
    child = client.child
    if client.mcp:
        await client.initialize(fixture=False)
    else:
        response = await client("open", target=dict(app="octo.fixture", window="settings"))
        require(response == {"status": "disabled"})
    result = await asyncio.to_thread(
        subprocess.run, ["/usr/sbin/lsof", "-nP", "-p", str(child.pid), "-Fft"],
        capture_output=True, text=True, timeout=2, check=True,
    )
    require(not result.stderr and child.returncode is None)
    verify_descriptors(child.pid, result.stdout)
    child.stdin.close()
    require(await child.stdout.read(1) == b"" and await child.wait() == 0)


async def main():
    require(sys.platform == "darwin" and len(sys.argv) == 1)
    for name in ("api", "cli", "mcp"):
        async with session_client(name, "disabled", defaults=True) as client:
            await asyncio.wait_for(probe(client), TIMEOUT)
        print(f"PASS {name} stdio, no Internet socket at observation")


if __name__ == "__main__":
    asyncio.run(main())
