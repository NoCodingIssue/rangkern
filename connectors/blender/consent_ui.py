"""Opt-in Blender panel. The caller supplies a reviewed disposable session request."""

import bpy


_VIEW = None


class _Decision:
    @classmethod
    def poll(cls, context):
        return _VIEW is not None and _VIEW.scene_is_current(context) and _VIEW.consent.state == cls.state

    def execute(self, context):
        if not self.poll(context) or not getattr(_VIEW.consent, self.action)():
            return {"CANCELLED"}
        return {"FINISHED"}


class RANGKERN_OT_approve(_Decision, bpy.types.Operator):
    bl_idname = "rangkern_fixture.approve"
    bl_label = "Approve Read-only Session"
    state = "pending"
    action = "approve"


class RANGKERN_OT_reject(_Decision, bpy.types.Operator):
    bl_idname = "rangkern_fixture.reject"
    bl_label = "Reject Session"
    state = "pending"
    action = "reject"


class RANGKERN_OT_revoke(_Decision, bpy.types.Operator):
    bl_idname = "rangkern_fixture.revoke"
    bl_label = "Revoke Access"
    state = "active"
    action = "revoke"


class RANGKERN_PT_consent(bpy.types.Panel):
    bl_idname = "RANGKERN_PT_consent"
    bl_label = "Rangkern Consent Fixture"
    bl_space_type = "VIEW_3D"
    bl_region_type = "UI"
    bl_category = "Rangkern"

    def draw(self, context):
        layout = self.layout
        if _VIEW is None or not _VIEW.scene_is_current(context):
            layout.label(text="Authorized scene unavailable")
            return
        for text in _VIEW.lines:
            layout.label(text=text)
        state = _VIEW.consent.state
        layout.label(text="Session: " + state.replace("_", " "))
        if state == "pending":
            layout.operator(RANGKERN_OT_approve.bl_idname)
            layout.operator(RANGKERN_OT_reject.bl_idname)
        elif state == "active":
            layout.operator(RANGKERN_OT_revoke.bl_idname)


CLASSES = (RANGKERN_OT_approve, RANGKERN_OT_reject, RANGKERN_OT_revoke, RANGKERN_PT_consent)


def register(view):
    global _VIEW
    if _VIEW is not None:
        raise RuntimeError("consent view already registered")
    registered = []
    try:
        for cls in CLASSES:
            bpy.utils.register_class(cls)
            registered.append(cls)
    except Exception:
        for cls in reversed(registered):
            bpy.utils.unregister_class(cls)
        raise
    _VIEW = view


def unregister():
    global _VIEW
    if _VIEW is not None:
        _VIEW = None
        for cls in reversed(CLASSES):
            bpy.utils.unregister_class(cls)
