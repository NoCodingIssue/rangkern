"""Disposable read-only consent demo, launched only by its reviewed test driver."""

from hashlib import sha256
import json
import os
from pathlib import Path
import socket
import sys
import time
from types import ModuleType

import bpy


ROOT = Path(__file__).resolve().parents[2]
TTL_MS, IO_MS, QUOTA = 40_000, 8000, 4
SCOPE = {"version": 1, "resource": "fixture-scene", "access": "read_only", "integer_range": None}


def modules():
    # The Rust driver writes the compiled-in inventory to the private copy.
    with (ROOT / "fixture.sha256").open("rb") as stream:
        inventory = stream.read(4097)
    if len(inventory) > 4096 or sha256(inventory).hexdigest() != os.environ["AF_TEST_INVENTORY_SHA256"]:
        raise ValueError("fixture inventory integrity")
    pins = dict(line.split("  ", 1)[::-1] for line in inventory.decode("ascii").splitlines())
    loader_path = "sdk/python/fixture_imports.py"
    with (ROOT / loader_path).open("rb") as stream:
        source = stream.read(64 * 1024 + 1)
    if len(source) > 64 * 1024 or sha256(source).hexdigest() != pins[loader_path]:
        raise ValueError("fixture loader integrity")
    loader = ModuleType("fixture_imports")
    exec(compile(source, loader_path, "exec", dont_inherit=True), loader.__dict__)

    def load(name, path):
        return loader.load_fixture_module(name, ROOT / path, pins[path])

    transport = load("application_transport", "sdk/python/application_transport.py")
    policy = load("session_consent", "sdk/python/session_consent.py")
    connector = load("connector", "connectors/blender/connector.py")
    panel = load("consent_ui", "connectors/blender/consent_ui.py")
    return transport, policy, connector, panel


def report(label, value):
    print("AF_" + label + " " + json.dumps(value, separators=(",", ":")), flush=True)


def independent(scene):
    kinds = [obj.type for obj in scene.objects]
    settings = scene.render
    return {"blender_version": "3.6.23", "scene_available": True, "objects": len(kinds),
            "meshes": kinds.count("MESH"), "armatures": kinds.count("ARMATURE"),
            "cameras": kinds.count("CAMERA"), "lights": kinds.count("LIGHT"),
            "frame_start": scene.frame_start, "frame_end": scene.frame_end,
            "frame_current": scene.frame_current, "render_engine": "workbench",
            "resolution_x": settings.resolution_x, "resolution_y": settings.resolution_y,
            "resolution_percentage": settings.resolution_percentage, "active_camera": scene.camera is not None}


def run():
    assert not bpy.app.background and bpy.app.version == (3, 6, 23) and sys.version_info[:2] == (3, 10)
    assert not bpy.data.filepath
    sys.dont_write_bytecode = True
    transport, policy, connector, panel = modules()
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_WORKBENCH"
    identity = scene.as_pointer()
    before = independent(scene)
    channel = socket.socket(fileno=int(os.environ["AF_TEST_SOCKET_FD"]))
    channel.setblocking(False)
    service = None
    load_invalidated = False

    def current(context):
        try:
            return (not load_invalidated and context.scene is not None and context.scene.as_pointer() == identity
                    and scene.as_pointer() == identity and not bpy.data.filepath)
        except ReferenceError:
            return False

    def start():
        entered = time.monotonic_ns()
        nonlocal service
        if not current(bpy.context):
            raise ValueError("scene changed")
        local = transport.Approval(connector.CAPABILITY, SCOPE, ttl_ms=TTL_MS, io_ms=IO_MS, max_requests=QUOTA)
        report("DECISION", "approved")
        key, grant = transport.read_bootstrap(sys.stdin.buffer)
        service = connector.activate(channel, key, grant, approval=local)
        report("ACTIVE", (time.monotonic_ns() - entered) / 1_000_000)
        return service.stop

    consent = policy.PendingConsent(start, channel.close)

    def before_load(*_):
        nonlocal load_invalidated
        load_invalidated = True
        channel.close()

    class View:
        lines = ("Blender 3.6.23 · disposable verification", "Resource: factory test scene",
                 "Capability: blender.scene.info", "Access: read-only", "Frame interval: none",
                 "Lifetime: 40 seconds after approval", "Quota: 4 requests",
                 "Stop with Revoke Access")

        def scene_is_current(self, context):
            return current(context)

    view = View()
    view.consent = consent
    panel.register(view)
    bpy.app.handlers.load_pre.append(before_load)
    report("READY", before)

    def monitor():
        if not current(bpy.context):
            consent.end("scene_changed")
        elif consent.state == "pending" and consent.check_deadline():
            try:
                incoming = channel.recv(1, socket.MSG_PEEK)
            except (BlockingIOError, InterruptedError):
                incoming = None
            except OSError:
                incoming = b""
            if incoming is not None:
                consent.end("premature_client_data" if incoming else "client_disconnected")
        elif consent.state == "active" and service.peer.closed:
            consent.end("session_closed")
        if consent.state in ("pending", "active"):
            for area in bpy.context.screen.areas if bpy.context.screen else ():
                if area.type == "VIEW_3D":
                    area.tag_redraw()
            return 0.1
        if consent.state == "rejected":
            report("DECISION", "rejected")
        report("TERMINAL", consent.state)
        if current(bpy.context):
            assert independent(scene) == before
        if before_load in bpy.app.handlers.load_pre:
            bpy.app.handlers.load_pre.remove(before_load)
        panel.unregister()
        bpy.ops.wm.quit_blender()
        return None

    bpy.app.timers.register(monitor, first_interval=0.1, persistent=True)


if __name__ == "__main__":
    run()
