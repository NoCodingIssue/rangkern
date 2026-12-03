"""Launch only from the Rust verification test. Builds a disposable scene in memory."""

from collections import Counter
import json
import os
from pathlib import Path
import socket
import sys
import time

import bpy

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "sdk/python"))
import connector
from application_transport import Approval, read_bootstrap
from application_binding import Binding


def announce(label, value):
    print(f"AF_{label} " + json.dumps(value, separators=(",", ":")), flush=True)


def setup(count):
    scene = bpy.context.scene
    for old in tuple(scene.objects):
        bpy.data.objects.remove(old, do_unlink=True)
    mesh = bpy.data.meshes.new("Fixture mesh")
    camera = bpy.data.cameras.new("Fixture camera")
    light = bpy.data.lights.new("Fixture light", "POINT")
    armature = bpy.data.armatures.new("Fixture armature")
    for index in range(count):
        data = (mesh, camera, light, armature)[index] if index < 4 else None
        item = bpy.data.objects.new(f"Synthetic {index}", data)
        scene.collection.objects.link(item)
        if index == 1:
            scene.camera = item
    scene.frame_start = 2
    scene.frame_end = 31
    scene.frame_set(7)
    scene.render.resolution_x = 640
    scene.render.resolution_y = 360
    scene.render.resolution_percentage = 50
    scene.render.engine = "BLENDER_WORKBENCH"
    return scene


def independent(scene):
    kinds = Counter(obj.type for obj in list(scene.objects))
    return {"blender_version": "3.6.23", "scene_available": True, "objects": len(scene.objects),
            "meshes": kinds["MESH"], "armatures": kinds["ARMATURE"], "cameras": kinds["CAMERA"],
            "lights": kinds["LIGHT"], "frame_start": scene.frame_start, "frame_end": scene.frame_end,
            "frame_current": scene.frame_current, "render_engine": "workbench",
            "resolution_x": scene.render.resolution_x, "resolution_y": scene.render.resolution_y,
            "resolution_percentage": scene.render.resolution_percentage, "active_camera": scene.camera is not None}


def frame_scene():
    scene = bpy.context.scene
    for item in tuple(scene.objects):
        bpy.data.objects.remove(item, do_unlink=True)
    for collection in tuple(scene.collection.children):
        scene.collection.children.unlink(collection)
    scene.world = None
    if scene.sequence_editor is not None:
        scene.sequence_editor_clear()
    scene.render.engine = "BLENDER_WORKBENCH"
    scene.frame_start = 1
    scene.frame_end = 150
    scene.frame_set(7)
    return scene


def state(scene):
    return {"frame": scene.frame_current, "objects": [(o.name, tuple(o.location)) for o in scene.objects],
            "actions": len(bpy.data.actions), "keyframes": sum(len(curve.keyframe_points)
            for action in bpy.data.actions for curve in action.fcurves), "file": bpy.data.filepath}


def run():
    assert bpy.app.version == (3, 6, 23) and sys.version_info[:2] == (3, 10)
    count = int(os.environ["AF_TEST_OBJECTS"])
    action = os.environ["AF_TEST_ACTION"]
    mode = os.environ.get("AF_TEST_MODE", "legacy")
    if (count not in (4, 128, 1024, 4097) or mode not in ("legacy", "scoped_info", "timeline")
            or action not in ("none", "stop", "replace", "load", "queued", "unsafe", "busy")):
        raise ValueError("fixture selection")
    scene = frame_scene() if mode == "timeline" else setup(count)
    if action == "unsafe":
        item = bpy.data.objects.new("Fixture guard", None)
        scene.collection.objects.link(item)
    before = state(scene)
    expected = independent(scene)
    approval = timeline = None
    if mode != "legacy":
        mutating = mode == "timeline"
        capability = connector.TIMELINE if mutating else connector.CAPABILITY
        interval = {"field": "frame", "min": 10, "max": 120} if mutating else None
        approval = Approval(capability, {"version": 1, "resource": "fixture-scene",
                            "access": "mutating" if mutating else "read_only", "integer_range": interval},
                            ttl_ms=40_000, io_ms=8000, max_requests=32)
        if mutating:
            timeline = Binding(Path(__file__).with_name("timeline.binding.json").read_bytes(),
                               binding="blender-frame-set-fixture", capability=capability, behavior="mutating")
    fixture_file = Path.cwd() / "replacement.blend"
    if action == "load":
        bpy.ops.wm.save_as_mainfile(filepath=str(fixture_file), check_existing=False, copy=True)
    announce("READY", expected)
    fd = int(os.environ["AF_TEST_SOCKET_FD"])
    key, grant = read_bootstrap(sys.stdin.buffer)

    base_tick = connector.Connector.tick
    base_scene = connector.scene_info
    base_frame = connector.Connector._change_frame
    inspect_samples, pump_samples, schedule = [], [], []
    last = None

    def observed_tick(self):
        nonlocal last
        now = time.perf_counter_ns()
        if last is not None and len(schedule) < 64:
            schedule.append(now - last)
        last = now
        result = base_tick(self)
        if len(pump_samples) < 64:
            pump_samples.append(time.perf_counter_ns() - now)
        return result

    def observed_scene(selected):
        start = time.perf_counter_ns()
        result = base_scene(selected)
        if len(inspect_samples) < 64:
            inspect_samples.append(time.perf_counter_ns() - start)
        return result

    def observed_frame(self, arguments):
        start = time.perf_counter_ns()
        result = base_frame(self, arguments)
        if len(inspect_samples) < 64:
            inspect_samples.append(time.perf_counter_ns() - start)
        return result

    connector.Connector.tick = observed_tick
    connector.Connector._change_frame = observed_frame
    connector.scene_info = observed_scene
    service = connector.activate(socket.socket(fileno=fd), key, grant, approval=approval, timeline=timeline)
    del key, grant
    announce("ACTIVE", bpy.app.background)
    started = time.monotonic()
    if action == "busy":
        time.sleep(0.30)
    taken = False

    def supervise():
        nonlocal taken
        if action in ("stop", "load", "replace", "queued") and not taken and service.peer.seq == 2 and not service.peer.pending:
            taken = True
            if mode == "timeline":
                assert scene.frame_current == 120
            else:
                assert independent(scene) == expected
            if action in ("stop", "queued"):
                service.stop()
            elif action == "load":
                bpy.ops.wm.open_mainfile(filepath=str(fixture_file), load_ui=False, use_scripts=False)
                assert service.peer.closed
            else:
                replacement = bpy.data.scenes.new("Fixture replacement")
                if bpy.app.background:
                    with bpy.context.temp_override(scene=replacement):
                        assert service.tick() is None
                else:
                    bpy.context.window.scene = replacement

        if service.peer.closed:
            after = None
            if action != "load":
                after = state(scene)
                if mode == "timeline":
                    assert {**after, "frame": before["frame"]} == before
                elif action != "replace":
                    assert independent(scene) == expected
            service.stop()
            assert service.on_load not in bpy.app.handlers.load_pre
            assert not bpy.app.timers.is_registered(service.timer)
            announce("STATS", {"inspection_ns": inspect_samples, "schedule_ns": schedule, "pump_ns": pump_samples,
                               "frame": after["frame"] if after is not None else None})
            if not bpy.app.background:
                bpy.ops.wm.quit_blender()
            return None
        if time.monotonic() - started > 55:
            service.stop()
        return connector.POLL_SECONDS

    if bpy.app.background:
        while True:
            interval = supervise()
            if interval is None:
                break
            service.tick()
            time.sleep(interval)
    else:
        bpy.app.timers.register(supervise, persistent=False)


if __name__ == "__main__":
    run()
