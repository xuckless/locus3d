"""Writes what a .blend holds for the game as .glb files. It runs in a Blender of its own, on the saved file (job.py): so a
person's Blender neither waits nor has anything in it changed, and an agent gets exactly the same files.
"""

import json
import os
import re
import struct
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

import bpy

from . import project as projects
from . import schema
from .project import Trouble

# The engine's components on an object: a custom property that holds JSON, {"RigidBody": "Dynamic"}. In the file it is an
# object in the extras of the glTF node.
COMPONENTS = "locus"
# Properties of the add-on itself, which the exporter takes for custom ones.
OURS = ("locus_export", "locus_form")

# Of Blender's own exporter, where it is not its default. Later steps of the bridge (baked materials, physics) go before it,
# into `prepare`: the file is thrown away after the export.
OPTIONS = {
    "export_format": "GLB",
    "use_active_scene": True,
    # Y up, in metres, as glTF and the engine have it.
    "export_yup": True,
    # Custom properties.
    "export_extras": True,
    # Every action by its name, also those not in use now.
    "export_animation_mode": "ACTIONS",
    "export_skins": True,
    "export_morph": True,
    "export_lights": True,
    # The game has cameras of its own.
    "export_cameras": False,
    # `prepare` does it, because here it would lose the shape keys.
    "export_apply": False,
}


class Settings(bpy.types.PropertyGroup):
    """Of one scene. An untouched file needs none of them."""

    on_save: bpy.props.BoolProperty(
        name="Export on Save", default=True, description="Write this scene's files whenever the .blend is saved"
    )
    project: bpy.props.StringProperty(
        name="Project",
        subtype="DIR_PATH",
        description="The game's directory. Empty: the nearest one above the .blend that has scenes/ or assets/",
    )
    folder: bpy.props.StringProperty(name="Folder", default="models", description="Where the files go, in assets/")


def register():
    bpy.utils.register_class(Settings)
    bpy.types.Scene.locus_export = bpy.props.PointerProperty(type=Settings)


def unregister():
    del bpy.types.Scene.locus_export
    bpy.utils.unregister_class(Settings)


@dataclass
class File:
    """One .glb to be."""

    scene: bpy.types.Scene
    # None: the whole scene.
    collection: bpy.types.Collection | None
    project: Path
    # In the project's assets/, as the engine's Model names it.
    path: str

    @property
    def source(self):
        return f"collection {self.collection.name}" if self.collection else f"scene {self.scene.name}"


def project_of(scene):
    chosen = scene.locus_export.project
    if chosen:
        path = Path(bpy.path.abspath(chosen))
        if not path.is_dir():
            raise Trouble(f"the project {path} is not there")
        return path
    found = projects.find(Path(bpy.data.filepath).parent) if bpy.data.filepath else None
    if found is None:
        raise Trouble("this .blend is in no project: save it under a directory with scenes/ or assets/, or choose one")
    return found


def plan(scene):
    """The files of a scene: one for each collection in it that is marked as an asset or, with none, one for all of it."""
    project = project_of(scene)
    folder = Path(scene.locus_export.folder)
    if folder.is_absolute() or ".." in folder.parts:
        raise Trouble(f"the folder {folder} is not inside assets/")
    marked = [
        collection
        for collection in scene.collection.children_recursive
        # A linked one is written by its own .blend.
        if collection.asset_data and not collection.library
    ]
    whole = Path(bpy.data.filepath).stem
    if len(bpy.data.scenes) > 1:
        whole += f"-{scene.name}"
    files = {}
    for name, collection in [(collection.name, collection) for collection in marked] or [(whole, None)]:
        # "#" is where the engine's asset paths name a part of a file.
        path = (folder / (re.sub(r"[^\w\-. ]", "_", name).strip(". ") + ".glb")).as_posix()
        if other := files.get(path.casefold()):
            raise Trouble(f"{other.collection.name!r} and {name!r} would both be {path}: rename one")
        files[path.casefold()] = File(scene, collection, project, path)
    return list(files.values())


def prepare(file):
    """Makes the scene ready for Blender's exporter. Yields what a person should know."""
    if file.collection:
        reveal(file.scene.view_layers[0].layer_collection, file.collection)
    if (scale := file.scene.unit_settings.scale_length) != 1.0:
        yield f"the unit scale is {scale:g}, but 1 is always written as a metre: scale the objects and set it to 1"
    for library in bpy.data.libraries:
        if not os.path.exists(bpy.path.abspath(library.filepath)):
            yield f"the linked file {library.filepath} is missing"
    for image in bpy.data.images:
        if image.source == "FILE" and image.users and not image.packed_file:
            if not os.path.exists(bpy.path.abspath(image.filepath, library=image.library)):
                yield f"the image {image.filepath or image.name} is missing"
    types = projects.read_types(file.project)
    for owner in objects_of(file):
        if owner.type == "MESH" and any(modifier.type != "ARMATURE" for modifier in owner.modifiers):
            if owner.data.shape_keys:
                yield f"{owner.name}: its modifiers are left out, as they can't be applied to shape keys"
            else:
                apply_modifiers(owner)
        try:
            components = read_components(owner)
        except ValueError as error:
            raise Trouble(f"{owner.name}: its components are not JSON: {error}") from error
        if types:
            for trouble in schema.troubles(types, components):
                yield f"{owner.name}: {trouble}"


def objects_of(file):
    return list((file.collection or file.scene.collection).all_objects)


def reveal(layer, collection):
    """Takes a collection, and those it is in, back into the view layer: collections kept as assets are often left out."""
    if layer.collection == collection or collection in layer.collection.children_recursive:
        layer.exclude = False
        for child in layer.children:
            reveal(child, collection)


def apply_modifiers(owner):
    """All but the armature's, which is the skin."""
    skins = [modifier for modifier in owner.modifiers if modifier.type == "ARMATURE"]
    shown = [modifier.show_viewport for modifier in skins]
    for modifier in skins:
        modifier.show_viewport = False
    depsgraph = bpy.context.evaluated_depsgraph_get()
    old, name = owner.data, owner.data.name
    mesh = bpy.data.meshes.new_from_object(
        owner.evaluated_get(depsgraph), preserve_all_data_layers=True, depsgraph=depsgraph
    )
    for modifier in [modifier for modifier in owner.modifiers if modifier not in skins]:
        owner.modifiers.remove(modifier)
    for modifier, show in zip(skins, shown):
        modifier.show_viewport = show
    owner.data = mesh
    if not old.users:
        old.name = ""
    mesh.name = name


def read_components(owner):
    components = json.loads(owner.get(COMPONENTS, "{}"))
    if not isinstance(components, dict):
        raise ValueError("they must be an object, by name")
    return components


def tidy(data):
    """The .glb with the engine's components as JSON and without the add-on's own properties."""
    size, _ = struct.unpack_from("<II", data, 12)
    gltf = json.loads(data[20 : 20 + size])
    for things in gltf.values():
        for thing in things if isinstance(things, list) else []:
            extras = thing.get("extras") if isinstance(thing, dict) else None
            if not isinstance(extras, dict):
                continue
            for name in OURS:
                extras.pop(name, None)
            if isinstance(extras.get(COMPONENTS), str):
                extras[COMPONENTS] = json.loads(extras[COMPONENTS])
            if not extras:
                del thing["extras"]
    text = json.dumps(gltf, ensure_ascii=False, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    rest = data[20 + size :]
    head = struct.pack("<4sII", b"glTF", 2, 20 + len(text) + len(rest))
    return head + struct.pack("<I4s", len(text), b"JSON") + text + rest


def write(file):
    """Exports one file. Gives its row of the report."""
    row = {"path": f"assets/{file.path}", "from": file.source, "state": "failed", "warnings": []}
    try:
        if not objects_of(file):
            raise Trouble("there is nothing in it")
        with bpy.context.temp_override(scene=file.scene, view_layer=file.scene.view_layers[0]):
            row["warnings"].extend(prepare(file))
            with tempfile.TemporaryDirectory() as directory:
                made = Path(directory, "made.glb")
                chosen = {"collection": file.collection.name} if file.collection else {}
                bpy.ops.export_scene.gltf(filepath=str(made), **chosen, **OPTIONS)
                data = tidy(made.read_bytes())
        is_new = projects.replace(file.project / "assets" / file.path, data, file.project)
        row["state"] = "written" if is_new else "unchanged"
    except (Trouble, OSError, RuntimeError, ValueError) as error:
        row["error"] = str(error).strip()
    return row


def run(blend, only_on_save):
    report = {"blend": blend, "files": []}
    try:
        # Blender goes on with an empty scene when it can't read a file.
        if not bpy.data.filepath or not os.path.samefile(bpy.data.filepath, blend):
            raise Trouble(f"Blender can't open {blend}")
        for scene in bpy.data.scenes:
            if only_on_save and not scene.locus_export.on_save:
                continue
            files = plan(scene)
            try:
                projects.fetch_types(files[0].project)
            except (Trouble, OSError, ValueError) as error:
                print(f"no types from the engine: {error}", file=sys.stderr)
            bpy.context.window_manager.windows[0].scene = scene
            report["files"].extend(write(file) for file in files)
    except (Trouble, OSError) as error:
        report["error"] = str(error)
    return report


def main():
    """After "--": the file and, for a save, --on-save. The report goes to stdout, everything Blender says to stderr."""
    out = os.fdopen(os.dup(1), "w")
    os.dup2(2, 1)
    blend, *flags = sys.argv[sys.argv.index("--") + 1 :]
    register()
    report = run(blend, "--on-save" in flags)
    print(json.dumps(report), file=out, flush=True)
    is_failed = "error" in report or any(row["state"] == "failed" for row in report["files"])
    sys.exit(1 if is_failed else 0)
