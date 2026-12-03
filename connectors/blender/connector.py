"""Inactive, test-only Blender 3.6 application reference."""

import threading

import bpy

from application_transport import InvalidArguments, Peer, Rejected


CAPABILITY = "blender.scene.info"
TIMELINE = "blender.timeline.frame.set"
MAX_OBJECTS = 4096
POLL_SECONDS = 0.005
ENGINE = {"BLENDER_EEVEE": "eevee", "CYCLES": "cycles", "BLENDER_WORKBENCH": "workbench"}
OBJECT_FIELDS = {"MESH": "meshes", "ARMATURE": "armatures", "CAMERA": "cameras", "LIGHT": "lights"}


def _main_thread():
    if threading.current_thread() is not threading.main_thread():
        raise RuntimeError("main thread required")


def scene_info(scene):
    _main_thread()
    counts = {"objects": 0, "meshes": 0, "armatures": 0, "cameras": 0, "lights": 0}
    for index, obj in enumerate(scene.objects):
        if index == MAX_OBJECTS:
            raise Rejected()
        counts["objects"] += 1
        field = OBJECT_FIELDS.get(obj.type)
        if field is not None:
            counts[field] += 1
    render = scene.render
    return {"blender_version": ".".join(str(part) for part in bpy.app.version), "scene_available": True,
            **counts, "frame_start": scene.frame_start, "frame_end": scene.frame_end,
            "frame_current": scene.frame_current, "render_engine": ENGINE.get(render.engine, "other"),
            "resolution_x": render.resolution_x, "resolution_y": render.resolution_y,
            "resolution_percentage": render.resolution_percentage, "active_camera": scene.camera is not None}


class Connector:
    def __init__(self, channel, key, grant, *, approval=None, timeline=None):
        _main_thread()
        if bpy.app.version[:2] != (3, 6):
            raise ValueError("Blender 3.6 required")
        scene = bpy.context.scene
        if scene is None:
            raise ValueError("scene required")
        self.scene = scene
        self.identity = scene.as_pointer()
        self.timer = self.tick
        self.on_load = self._before_load
        self.timeline = timeline
        operations = {CAPABILITY: self._inspect}
        if timeline is not None:
            if approval is None:
                raise ValueError("timeline requires separate approval")
            operations[TIMELINE] = self._set_frame
        self.peer = Peer(channel, key, grant, "blender", "agentforge.blender", operations,
                         approval=approval, mutations=(TIMELINE,))
        try:
            bpy.app.handlers.load_pre.append(self.on_load)
            bpy.app.timers.register(self.timer, persistent=False)
        except Exception:
            self.stop()
            raise

    def _inspect(self, arguments):
        if arguments:
            raise InvalidArguments()
        return scene_info(self.scene)

    def _set_frame(self, arguments):
        return self.timeline.invoke(self._change_frame, arguments)

    def _change_frame(self, arguments):
        _main_thread()
        scene = self.scene
        # The initial fixture profile is deliberately limited to an empty,
        # local, unsaved scene. Check again immediately before evaluation.
        handlers = bpy.app.handlers
        if (bpy.data.filepath or bpy.data.libraries or bpy.data.texts or bpy.data.actions
                or scene.library is not None or scene.objects or scene.collection.children
                or scene.world is not None or scene.animation_data is not None or scene.use_nodes
                or scene.frame_subframe != 0.0 or scene.rigidbody_world is not None or scene.sequence_editor is not None
                or any(getattr(handlers, name) for name in ("frame_change_pre", "frame_change_post",
                       "depsgraph_update_pre", "depsgraph_update_post", "animation_playback_pre",
                       "animation_playback_post"))):
            raise RuntimeError("scene outside the controlled frame profile")
        previous = scene.frame_current
        frame = arguments["frame"]
        if frame != previous:
            scene.frame_set(frame)
        current = scene.frame_current
        if frame != current:
            raise RuntimeError("unexpected frame")
        return {"previous_frame": previous, "current_frame": current, "changed": previous != current}

    def tick(self):
        _main_thread()
        try:
            current = bpy.context.scene
            approved = (self.scene is not None and self.scene.as_pointer() == self.identity
                        and current is not None and current.as_pointer() == self.identity)
        except ReferenceError:
            approved = False
        if not approved or not self.peer.pump():
            self._close()
            return None
        return POLL_SECONDS

    def _close(self):
        self.peer.close()
        if self.on_load in bpy.app.handlers.load_pre:
            bpy.app.handlers.load_pre.remove(self.on_load)
        self.scene = None

    def stop(self):
        _main_thread()
        self._close()
        if bpy.app.timers.is_registered(self.timer):
            bpy.app.timers.unregister(self.timer)

    def _before_load(self, *_):
        # Blender removes non-persistent callbacks on load. Defer removal if
        # loading fails so we do not mutate the handler list during dispatch.
        self.peer.close()
        self.scene = None


def activate(channel, key, raw_grant, *, approval=None, timeline=None):
    """Called explicitly by an approved main-thread bootstrap in the fixture."""
    try:
        return Connector(channel, key, raw_grant, approval=approval, timeline=timeline)
    except Exception:
        channel.close()
        raise
