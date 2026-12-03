"""Verify the media tool with an isolated Codex app-server and zero model turns."""

import argparse
import json
import os
from pathlib import Path
from queue import Queue
import subprocess
import sys
import tempfile
from threading import Thread

from verify_native import CLASSIC, MEDIA, ROOT, SYSTEM, create_media, encode, native, tool_path


RELAY = '''
import json, subprocess, sys
from threading import Thread

log, binary, *launcher_args = sys.argv[1:]
child = subprocess.Popen([binary, "mcp", "serve", *launcher_args],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE)
ids = set()

def upstream():
    with child.stdin:
        for line in sys.stdin.buffer:
            message = json.loads(line)
            if message.get("method") == "initialize":
                ids.add(message["id"])
            child.stdin.write(line)
            child.stdin.flush()

Thread(target=upstream, daemon=True).start()
with open(log, "w", buffering=1) as trace:
    for line in child.stdout:
        message = json.loads(line)
        if message.get("id") in ids:
            trace.write(message["result"]["protocolVersion"] + "\\n")
        if message.get("error", {}).get("code") == -32602:
            trace.write("invalid-params\\n")
        sys.stdout.buffer.write(line)
        sys.stdout.buffer.flush()
sys.exit(child.wait())
'''


def verify(root, binary):
    workspace = root / "fixtures"
    workspace.mkdir()
    fixture = create_media(workspace / "selected.mp4")
    other = create_media(workspace / "other.mp4", (1, 0))
    expected = native(binary, "media", "info", "--file", fixture, "--json")[0]
    verify_session(root, binary, workspace, "--media-file", fixture, SYSTEM + [MEDIA],
                   MEDIA, expected, other)


def verify_session(root, binary, workspace, option, fixture, tools, tool, expected, other,
                   result_profile=None):
    data, home = root / "codex", root / "home"
    data.mkdir()
    home.mkdir()
    relay = root / "relay.py"
    relay.write_text(RELAY)
    trace = root / "wire.txt"
    args = ["-B", str(relay), str(trace), str(binary), option, str(fixture)]
    if result_profile is not None:
        args += ["--result-profile", result_profile]
    (data / "config.toml").write_text(f'''
model = "local-verification-fixture"
model_provider = "fixture-loopback"
check_for_update_on_startup = false

[analytics]
enabled = false

[model_providers.fixture-loopback]
name = "Local placeholder"
base_url = "http://127.0.0.1:9/v1"
wire_api = "responses"

[mcp_servers.rangkern]
command = {json.dumps(sys.executable)}
args = {json.dumps(args)}
''')
    env = {"HOME": str(home), "CODEX_HOME": str(data), "TMPDIR": str(root),
           "XDG_CONFIG_HOME": str(home / ".config"), "PATH": os.defpath}
    with (root / "codex-stderr.log").open("w+b") as logs:
        proc = subprocess.Popen([tool_path("codex"), "app-server", "--stdio"],
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=logs, cwd=workspace, env=env)
        inbox = Queue()

        def read_stdout():
            for line in proc.stdout:
                inbox.put(line)
            inbox.put(b"")

        reader = Thread(target=read_stdout, daemon=True)
        reader.start()
        sequence = 0

        def send(message):
            proc.stdin.write(encode(message))
            proc.stdin.flush()

        def call(method, params):
            nonlocal sequence
            sequence += 1
            send({"id": sequence, "method": method, "params": params})
            while True:
                line = inbox.get(timeout=20)
                assert line, f"Codex closed during {method}"
                reply = json.loads(line)
                if reply.get("id") == sequence and "method" not in reply:
                    return reply

        try:
            init = call("initialize", {"clientInfo": {"name": "rangkern-fixture", "version": "1"},
                                       "capabilities": {"experimentalApi": True}})
            assert "result" in init
            send({"method": "initialized"})
            thread = call("thread/start", {"cwd": str(workspace), "ephemeral": True,
                                           "model": "local-verification-fixture", "modelProvider": "fixture-loopback"})
            tid = thread["result"]["thread"]["id"]
            status = call("mcpServerStatus/list", {"threadId": tid})
            server = next(s for s in status["result"]["data"] if s["name"] == "rangkern")
            assert set(server["tools"]) == set(tools)
            params = {"threadId": tid, "server": "rangkern", "tool": tool}
            result = call("mcpServer/tool/call", {**params, "arguments": {}})["result"]
            assert result["isError"] is False
            if result_profile == "text-v1":
                assert result.get("structuredContent") is None
            else:
                assert result["structuredContent"] == expected
            assert json.loads(result["content"][0]["text"]) == expected
            rejected = call("mcpServer/tool/call", {**params, "arguments": {"path": str(other)}})
            assert "error" in rejected or rejected.get("result", {}).get("isError") is True
            assert str(other) not in json.dumps(rejected)
            assert trace.read_text().splitlines() == [CLASSIC, "invalid-params"]
        finally:
            proc.stdin.close()
            try:
                code = proc.wait(timeout=12)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
                raise
            reader.join(timeout=2)
            proc.stdout.close()
    assert code == 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="rangkern-codex-verification-") as temp:
        verify(Path(temp).resolve(), args.binary.resolve(strict=True))
    print(f"Codex classic {CLASSIC}: media discovery, invocation, path rejection and zero model turns")


if __name__ == "__main__":
    main()
