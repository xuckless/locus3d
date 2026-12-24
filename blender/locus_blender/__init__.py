"""locus3d in Blender: exports into the game's project on every save, and puts the engine's components on objects."""

from pathlib import Path

import bpy
from bpy.app.handlers import persistent

from . import components, export, live
from . import project as projects
from .job import Job, failures
from .project import Trouble


class Exporting:
    """The export after a save. One runs at a time; saves meanwhile ask for one more."""

    job = None
    # The .blend to export when this one is done.
    next = None
    # Of the last one that ended.
    report = None


def start(blend):
    if Exporting.job:
        Exporting.next = blend
        return
    preferences = bpy.context.preferences.filepaths
    scripts = preferences.use_scripts_auto_execute
    try:
        Exporting.job = Job(blend, bpy.app.binary_path, ["--on-save"], scripts)
    except OSError as error:
        Exporting.report = {"blend": blend, "files": [], "error": str(error)}
        return
    if bpy.app.background:
        # Without a window no timer runs, and Blender may end right after the save.
        finish()
    else:
        bpy.app.timers.register(look_after, first_interval=0.1, persistent=True)


def look_after():
    if Exporting.job and Exporting.job.process.poll() is None:
        return 0.1
    finish()
    for window in bpy.context.window_manager.windows:
        for area in window.screen.areas:
            area.tag_redraw()
    return None


def finish():
    job, Exporting.job = Exporting.job, None
    if job is None:
        return
    Exporting.report = job.report()
    live.exported()
    # The export asked a running engine for its types.
    components.refresh(bpy.context.scene)
    lines = failures(Exporting.report)
    for line in lines:
        print(f"locus3d: {line}")
    if lines and not bpy.app.background:

        def draw(popup, _context):
            for line in lines:
                popup.layout.label(text=line)

        bpy.context.window_manager.popup_menu(draw, title="Not exported to the game", icon="ERROR")
    if blend := Exporting.next:
        Exporting.next = None
        start(blend)


def files_of(scene):
    """What the panel shows of a scene: its files, or why there are none."""
    try:
        return export.plan(scene), None
    except Trouble as trouble:
        return [], str(trouble)


@persistent
def after_save(blend, _more=None):
    blend = blend or bpy.data.filepath
    # One outside any project is no game's, and nobody is to be bothered.
    is_near = projects.find(Path(blend).parent) is not None
    if any(scene.locus_export.on_save and (is_near or scene.locus_export.project) for scene in bpy.data.scenes):
        start(blend)


@persistent
def after_load(_blend, _more=None):
    Exporting.report = None
    components.refresh(bpy.context.scene)


class ExportNow(bpy.types.Operator):
    """Write the files as the .blend was last saved"""

    bl_idname = "locus.export"
    bl_label = "Export Now"

    @classmethod
    def poll(cls, _context):
        return bool(bpy.data.filepath)

    def execute(self, _context):
        start(bpy.data.filepath)
        return {"FINISHED"}


class ExportPanel(bpy.types.Panel):
    bl_idname = "LOCUS_PT_export"
    bl_label = "locus3d"
    bl_space_type = "PROPERTIES"
    bl_region_type = "WINDOW"
    bl_context = "scene"

    def draw(self, context):
        layout, settings = self.layout, context.scene.locus_export
        layout.use_property_split = True
        layout.prop(settings, "on_save")
        layout.prop(settings, "project")
        layout.prop(settings, "folder")
        layout.prop(settings, "bake_size")
        layout.prop(context.window_manager, "locus_live")
        if live.Link.on and live.Link.trouble:
            layout.label(text=live.Link.trouble, icon="INFO")
        files, trouble = files_of(context.scene)
        if trouble:
            layout.label(text=trouble, icon="ERROR")
        report = Exporting.report or {"files": []}
        rows = {row["path"]: row for row in report["files"]}
        if files:
            box = layout.box()
            box.label(text=f"Into {files[0].project}", icon="FILE_FOLDER")
        for file in files:
            path = f"assets/{file.path}"
            row = rows.get(path, {})
            box.label(text=f"{path}  from {file.source}", icon="FILE_3D")
            box.label(text=f"    {row.get('error') or row.get('state', 'not exported yet')}")
            for warning in row.get("warnings", []):
                box.label(text=warning, icon="INFO")
            for baked in row.get("baked", []):
                box.label(text=f"Baked {baked}", icon="RENDER_STILL")
        if files and files[0].collection is None:
            box.label(text="Mark collections as assets to give each a file of its own")
        if "error" in report:
            layout.label(text=report["error"], icon="ERROR")
        layout.operator(ExportNow.bl_idname, text="Exporting..." if Exporting.job else None)


HANDLERS = ((bpy.app.handlers.save_post, after_save), (bpy.app.handlers.load_post, after_load))


def first_refresh():
    components.refresh(bpy.context.scene)


def register():
    export.register()
    components.register()
    live.register()
    bpy.utils.register_class(ExportNow)
    bpy.utils.register_class(ExportPanel)
    for handlers, handler in HANDLERS:
        handlers.append(handler)
    # While add-ons are being enabled there is no scene yet.
    bpy.app.timers.register(first_refresh, first_interval=0.0)


def unregister():
    for handlers, handler in HANDLERS:
        handlers.remove(handler)
    for timer in (first_refresh, look_after):
        if bpy.app.timers.is_registered(timer):
            bpy.app.timers.unregister(timer)
    bpy.utils.unregister_class(ExportPanel)
    bpy.utils.unregister_class(ExportNow)
    live.unregister()
    components.unregister()
    export.unregister()
