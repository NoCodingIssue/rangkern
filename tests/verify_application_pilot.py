"""Verify the offline fixture binding, private bootstrap and production denial."""

import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import socket
import struct
import sys
import tempfile
import time

from verify_native import NATIVE_ENV, ROOT, SYSTEM, Protocol, encode, run

sys.path.insert(0, str(ROOT / "sdk/python"))
from application_binding import Binding
from application_transport import Approval, InvalidArguments, Peer, read_bootstrap


TIMELINE = "blender.timeline.frame.set"
INFO = "blender.scene.info"
RECIPE = ROOT / "recipes/blender-frame-v1.json"
MODULE = ROOT / "connectors/blender"


def rejected(callback, failure=ValueError):
    try:
        callback()
    except failure:
        return
    raise AssertionError("unexpected acceptance")


def bootstrap_checks():
    record = b"{}"
    read, write = os.pipe()
    os.write(write, b"f" * 32 + struct.pack(">I", len(record)) + record)
    os.close(write)
    with os.fdopen(read, "rb") as stream:
        assert read_bootstrap(stream) == (b"f" * 32, record)
        assert stream.closed

    for prefix in (b"f" * 2, b"f" * 32 + struct.pack(">I", 1025),
                   b"f" * 32 + struct.pack(">I", 2) + b"{}extra"):
        read, write = os.pipe()
        with os.fdopen(read, "rb") as stream:
            os.write(write, prefix)
            os.close(write)
            rejected(lambda: read_bootstrap(stream, 0.1))
    read, write = os.pipe()
    try:
        with os.fdopen(read, "rb") as stream:
            os.write(write, b"f" * 3)
            started = time.monotonic()
            rejected(lambda: read_bootstrap(stream, 0.025))
            assert 0.020 <= time.monotonic() - started < 1
    finally:
        os.close(write)


def grant_checks():
    interval = {"field": "frame", "min": 10, "max": 120}
    scope = {"version": 1, "resource": "fixture-scene", "access": "mutating", "integer_range": interval}
    grant = {"protocol_version": 1, "application": "reference", "connector": "fixture.reference",
             "connector_version": 1, "session": "a" * 32, "capability": TIMELINE, "ttl_ms": 500,
             "io_ms": 100, "max_requests": 2, "scope": scope}
    ops = {TIMELINE: lambda args: args}

    def approval(capability=TIMELINE, limits=scope):
        return Approval(capability, limits, ttl_ms=500, io_ms=100, max_requests=2)


    left, right = socket.socketpair()
    with left, right:
        app_approval = approval()
        peer = Peer(left, b"f" * 32, encode(grant), "reference", "fixture.reference", ops,
                    approval=app_approval, mutations=(TIMELINE,))
        peer.close()
        replay, spare = socket.socketpair()
        with replay, spare:
            rejected(lambda: Peer(replay, b"f" * 32, encode(grant), "reference", "fixture.reference",
                                  ops, approval=app_approval, mutations=(TIMELINE,)))

    def offer(data, local=None, capability=TIMELINE):
        left, right = socket.socketpair()
        with left, right:
            return Peer(left, b"f" * 32, data, "reference", "fixture.reference",
                        {capability: lambda args: args}, approval=local, mutations=(TIMELINE,))

    rejected(lambda: offer(encode(grant)))
    read_scope = {**scope, "access": "read_only", "integer_range": None}
    rejected(lambda: offer(encode({**grant, "scope": read_scope}), approval(TIMELINE, read_scope)))
    rejected(lambda: offer(encode({**grant, "scope": {**scope, "resource": "another-scene"}}), approval()))
    rejected(lambda: offer(encode({**grant, "scope": {**scope, "integer_range": {**interval, "max": 121}}}),
                           approval()))
    rejected(lambda: offer(encode({**grant, "scope": {**scope, "integer_range": {**interval, "min": 121}}}),
                           approval()))
    rejected(lambda: offer(encode({**grant, "max_requests": 3}), approval()))
    rejected(lambda: offer(encode({**grant, "connector": "substituted"}), approval()))
    rejected(lambda: offer(encode(grant).replace(b'"scope":', b'"scope":{},"scope":'), approval()))
    short = Approval(TIMELINE, scope, ttl_ms=1, io_ms=100, max_requests=2)
    time.sleep(0.005)
    rejected(lambda: offer(encode(grant), short))


def peer_credentials():
    if sys.platform != "darwin":
        return
    libc = ctypes.CDLL(None, use_errno=True)
    libc.getpeereid.argtypes = (ctypes.c_int, ctypes.POINTER(ctypes.c_uint), ctypes.POINTER(ctypes.c_uint))
    listener, client = socket.socketpair()
    with listener, client:
        for endpoint in (listener, client):
            uid, gid = ctypes.c_uint(), ctypes.c_uint()
            assert libc.getpeereid(endpoint.fileno(), ctypes.byref(uid), ctypes.byref(gid)) == 0
            assert (uid.value, gid.value) == (os.geteuid(), os.getegid())
            # Darwin SOL_LOCAL and LOCAL_PEERPID. A pair created in one process
            # reports its creator, which is not application authentication.
            assert struct.unpack("i", endpoint.getsockopt(0, 2, 4))[0] == os.getpid()
        token = listener.getsockopt(0, 6, 32)
        assert len(token) == 32
    print("Darwin local sockets returned UID/GID, creator PID and a 32-byte audit token")


def binding_checks(binary, root):
    def call(*args, code=0):
        response = run([binary, "generate", *args, "--json"], env=NATIVE_ENV, code=code)
        assert not response.stderr
        return response.stdout

    evidence = ROOT / "examples/analysis/blender-frame.evidence.json"
    saved = ROOT / "examples/analysis/blender-frame.result.json"
    packet = json.loads(call("prepare", "--input", evidence))
    reviewed = json.loads(call("review", "--input", saved, "--evidence", evidence))
    assert packet["packet_id"] == reviewed["packet_id"] and reviewed["status"] == "draft_plan_ready"
    assert reviewed["human_review_required"] and not reviewed["production_authorized"]
    plan = root / "plan.json"
    plan.write_bytes(encode(reviewed["plan"]))
    args = ("emit", "--plan", plan, "--recipe", RECIPE)
    generated = call(*args)
    assert generated == call(*args)
    bundle = root / "bundle.json"
    bundle.write_bytes(generated)
    verify = ("verify", "--input", bundle, "--plan", plan, "--recipe", RECIPE)
    assert json.loads(call(*verify))["canonical_match"] is True
    artifacts = json.loads(generated)
    assert artifacts["production_authorized"] is False
    files = {f["path"]: f["content"] for f in artifacts["files"]}
    raw = files["connector/operation.json"].encode()
    assert raw == (MODULE / "timeline.binding.json").read_bytes()
    for line in (MODULE / "fixture.sha256").read_text().splitlines():
        digest, name = line.split("  ")
        assert digest == hashlib.sha256((ROOT / name).read_bytes()).hexdigest()
    binding = Binding(raw, binding="blender-frame-set-fixture", capability=TIMELINE, behavior="mutating")
    result = {"previous_frame": 7, "current_frame": 120, "changed": True}
    assert binding.invoke(lambda _: result, {"frame": 120}) == result
    rejected(lambda: binding.invoke(lambda _: result, {"frame": True}), InvalidArguments)
    rejected(lambda: binding.invoke(lambda _: result, {"frame": 120, "path": "fixture"}), InvalidArguments)
    rejected(lambda: binding.invoke(lambda _: {**result, "changed": 1}, {"frame": 120}), RuntimeError)
    rejected(lambda: Binding(raw, binding="substituted", capability=TIMELINE, behavior="mutating"))
    bundle.write_bytes(generated.replace(b"blender-frame-set-fixture", b"substituted"))
    assert json.loads(call(*verify, code=2))["error"] == "invalid_artifact"
    changed = json.loads(RECIPE.read_bytes())
    changed["application"]["input"][0]["shape"]["max"] += 1
    edited = root / "recipe.json"
    edited.write_bytes(encode(changed))
    assert json.loads(call("emit", "--plan", plan, "--recipe", edited, code=2))["error"] == "unreviewed_recipe"
    edited.write_bytes(RECIPE.read_bytes().replace(b'"max": 1048574', b'"max": 121, "max": 1048574', 1))
    assert json.loads(call("emit", "--plan", plan, "--recipe", edited, code=2))["error"] == "invalid_recipe"
    print(f"Evidence workflow: {len(files)} artifacts, {artifacts['total_bytes']} artifact bytes, "
          f"{len(raw)} generated binding bytes and {len(generated)} response bytes")


def production_denials(binary):
    for operation in (INFO, TIMELINE):
        response = run([binary, "request", "--json"], env=NATIVE_ENV, code=2, input_bytes=encode(
            {"protocol_version": 1, "capability": operation, "arguments": {}}))
        assert json.loads(response.stdout)["error"]["code"] == "unknown_capability"
    denial = run([binary, "mcp", "serve", "--blender-session", "fixture"], env=NATIVE_ENV, code=2)
    assert not denial.stdout and b"fixture" not in denial.stderr
    for modern in (False, True):
        for config in ((), ("--result-profile", "text-v1")):
            with Protocol(binary, config, modern) as peer:
                peer.initialize()
                assert peer.tools() == SYSTEM
                for tool in ("rangkern_blender_scene_info", "rangkern_blender_timeline_frame_set"):
                    assert peer.tool(tool)["error"]["code"] == -32602


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/rangkern")
    binary = parser.parse_args().binary.resolve(strict=True)
    bootstrap_checks()
    grant_checks()
    peer_credentials()
    with tempfile.TemporaryDirectory(prefix="rangkern-pilot-contract-") as temporary:
        binding_checks(binary, Path(temporary))
    production_denials(binary)
    print("Scoped approval, timeout, bootstrap replay, artifact integrity and production denial passed")


if __name__ == "__main__":
    main()
