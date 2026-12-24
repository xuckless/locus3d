"""Writes what a .blend holds for the game as .glb files. It runs in a Blender of its own, on the saved file (job.py): so a
person's Blender neither waits nor has anything in it changed, and an agent gets exactly the same files.
"""

import json
import math
import os
import re
import struct
import sys
import tempfile
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

import bmesh
import bpy

import numpy as np
from mathutils.kdtree import KDTree

from . import project as projects
from . import schema, skeleton
from .bake import bake
from .project import Trouble

# The engine's components on an object: a custom property that holds JSON, {"RigidBody": "Dynamic"}. In the file it is an
# object in the extras of the glTF node.
COMPONENTS = "locus"
JOINT = "Joint"
# How much a vertex of a cloth is held, from 0 to 1.
MASK = "_PIN"
# Properties of the add-on itself, which the exporter takes for custom ones.
OURS = ("locus_export", "locus_form")

# Of Blender's own exporter, where it is not its default. What it can't do is done before it, in `prepare`: the file is
# thrown away after the export.
OPTIONS = {
    "export_format": "GLB",
    "use_active_scene": True,
    # Y up, in metres, as glTF and the engine have it.
    "export_yup": True,
    # Custom properties.
    "export_extras": True,
    # Attributes whose names begin with "_", such as `MASK`.
    "export_attributes": True,
    # Hair goes out as lines. `drop_loose` takes away what else would.
    "use_mesh_edges": True,
    # Every action by its name, also those not in use now.
    "export_animation_mode": "ACTIONS",
    # Each from its own first frame, or a loop would begin with a pause.
    "export_anim_slide_to_zero": True,
    # `place_actions` does it, also with several armatures and for shape keys.
    "export_anim_single_armature": False,
    "export_skins": True,
    # The controls of a rig stay in Blender: what they do is written frame by frame on the bones that deform. `skeleton`
    # hangs them below each other, and needs every frame for it.
    "export_def_bones": True,
    "export_hierarchy_flatten_bones": True,
    "export_optimize_animation_size": False,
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
    bake_size: bpy.props.IntProperty(
        name="Baked Pictures",
        default=1024,
        min=16,
        max=8192,
        subtype="PIXEL",
        description="Width and height of the pictures made of materials that glTF can't express, such as noises",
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
    yield from leave_out(file)
    for owner in objects_of(file):
        if owner.type == "CURVES" and not grow(owner):
            yield f"{owner.name}: left out, as it has no strands"
    for owner in objects_of(file):
        if owner.type == "MESH":
            pin_cloth(owner)
        if owner.type == "MESH" and any(modifier.type != "ARMATURE" for modifier in owner.modifiers):
            if not apply_modifiers(owner):
                yield f"{owner.name}: its modifiers are left out, as its shape keys come out of them with different vertices"
    for owner in objects_of(file):
        if owner.type == "MESH" and owner.data.polygons:
            drop_loose(owner.data)
    # After the modifiers, which make the shape keys anew.
    place_actions(file)
    for rig in [owner for owner in objects_of(file) if owner.type == "ARMATURE"]:
        limit_joints(rig)
    types = projects.read_types(file.project)
    for owner in objects_of(file):
        bones = owner.data.bones if owner.type == "ARMATURE" else ()
        for part in (owner, *bones):
            name = owner.name if part == owner else f"{owner.name}, {part.name}"
            try:
                components = read_components(part)
            except ValueError as error:
                raise Trouble(f"{name}: its components are not JSON: {error}") from error
            if types:
                for trouble in schema.troubles(types, components):
                    yield f"{name}: {trouble}"


def objects_of(file):
    return list((file.collection or file.scene.collection).all_objects)


def leave_out(file):
    """Takes away what only helps to work: the shapes of a rig's controls, armatures that rigs were made from, and meshes
    that are off in the view and in renders alike."""
    off = {owner for owner in objects_of(file) if owner.type == "MESH" and owner.hide_viewport and owner.hide_render}
    off = {owner for owner in off if not owner.children}
    for owner in off:
        yield f"{owner.name}: left out, as it is disabled in viewports and in renders"
        bpy.data.objects.remove(owner)
    rigs = [owner for owner in objects_of(file) if owner.type == "ARMATURE"]
    shapes = {bone.custom_shape for rig in rigs for bone in rig.pose.bones if bone.custom_shape}
    used = {modifier.object for owner in objects_of(file) for modifier in owner.modifiers if modifier.type == "ARMATURE"}
    idle = {rig for rig in rigs if rig not in used and not rig.children and not (rig.animation_data)}
    # A lone skeleton is what the file is for.
    idle = idle if len(idle) < len(rigs) else set()
    for rig in idle:
        yield f"{rig.name}: left out, as nothing hangs on this armature and it has no action"
    for owner in shapes | idle:
        bpy.data.objects.remove(owner)


def skeleton_of(rig):
    """The bones that go out: those that deform, have components or carry an object. By name, with their parents."""
    carry = {child.parent_bone for child in rig.children if child.parent_type == "BONE"}
    for bone in rig.data.bones:
        bone.use_deform |= bone.name in carry or COMPONENTS in bone
    skins = {
        group.name
        for owner in bpy.data.objects
        if any(modifier.type == "ARMATURE" and modifier.object == rig for modifier in owner.modifiers)
        for group in owner.vertex_groups
    }
    return skeleton.parents([bone for bone in rig.data.bones if bone.use_deform], skins)


def limit_joints(rig):
    """A bone's Joint from the Limit Rotation constraint on it or on a control that lies where it does, unless it has one."""
    rest = rig.data.bones
    limits = {
        rest[bone.name]: constraint
        for bone in rig.pose.bones
        for constraint in bone.constraints
        if constraint.type == "LIMIT_ROTATION" and constraint.owner_space.startswith("LOCAL") and constraint.enabled
    }
    for name in skeleton_of(rig) if limits else ():
        bone = rest[name]
        limit = limits.get(bone) or next((limits[other] for other in limits if skeleton.lies_at(other, bone)), None)
        if limit is None:
            continue
        ends = {
            end: [
                round(math.degrees(getattr(limit, f"{end}_{axis}")), 3) if getattr(limit, f"use_limit_{axis}") else free
                for axis in "xyz"
            ]
            for end, free in (("min", -180), ("max", 180))
        }
        bone[COMPONENTS] = json.dumps({JOINT: ends} | read_components(bone))


def pin_cloth(owner):
    """What a cloth hangs by, as an attribute of its vertices: the pin group of a Cloth modifier or, without one, the group Pin.
    The engine moves the cloth, so the modifier goes, and leaves a component."""
    own = next((modifier for modifier in owner.modifiers if modifier.type == "CLOTH"), None)
    group = owner.vertex_groups.get(own and own.settings.vertex_group_mass or "Pin")
    if own:
        owner.modifiers.remove(own)
        owner[COMPONENTS] = json.dumps({"Cloth": {}} | read_components(owner))
    if group:
        held = [sum(of.weight for of in vertex.groups if of.group == group.index) for vertex in owner.data.vertices]
        owner.data.attributes.new(MASK, "FLOAT", "POINT").data.foreach_set("value", held)


def place_actions(file):
    """Puts every action on a track of what it moves. The exporter sees only those in use, and one can be in use at a time."""
    owners = [owner for owner in objects_of(file) if not owner.library]
    keys = {owner.data.shape_keys for owner in owners if owner.type == "MESH" and owner.data.shape_keys}
    for action in bpy.data.actions:
        for slot in action.slots:
            kind = [owner for owner in (*owners, *keys) if owner.id_type == slot.target_id_type]
            named = [owner for owner in kind if owner.name == slot.name_display]
            for owner in named or [owner for owner in kind if fits(action, slot, owner)]:
                moved = owner.animation_data or owner.animation_data_create()
                there = [moved.action, *(strip.action for track in moved.nla_tracks for strip in track.strips)]
                if action not in there:
                    track = moved.nla_tracks.new()
                    track.name = action.name
                    strip = track.strips.new(action.name, int(action.frame_range[0]), action)
                    strip.action_slot = slot


def fits(action, slot, owner):
    """Whether something of another name has most of the bones or shape keys that an action moves. Not all: an action keeps
    the curves of bones that a rig has lost."""
    curves = [curve for layer in action.layers for strip in layer.strips for curve in strip.channelbag(slot).fcurves]
    paths = {curve.data_path.rpartition("]")[0] + "]" for curve in curves if "]" in curve.data_path}
    return sum(has(owner, path) for path in paths) > len(paths) / 2


def has(owner, path):
    try:
        return owner.path_resolve(path) is not None
    except ValueError:
        return False


def grow(owner):
    """Puts a mesh of lines in the place of a Hair Curves object: every strand as its modifiers leave it, moved by the bones
    that move its surface where it grows. Gives whether there are any."""
    with resting():
        made = owner.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
        places = np.empty(len(made.points) * 3, dtype=np.float32)
        made.points.foreach_get("position", places)
        strands = [range(curve.first_point_index, curve.first_point_index + curve.points_length) for curve in made.curves]
        thick = [made.points[strand[0]].radius * 2 for strand in strands if len(strand) > 1]
    name, surface = owner.name, owner.data.surface
    if not thick:
        bpy.data.objects.remove(owner)
        return False
    owner.name = "Old"
    mesh = bpy.data.meshes.new(name)
    sides = [(a, a + 1) for strand in strands for a in strand[:-1]]
    # Without attributes: Blender's exporter mixes up those of lines. The first point of each is the root.
    mesh.from_pydata(places.reshape(-1, 3), sides, [])
    if owner.data.materials and owner.data.materials[0]:
        mesh.materials.append(plain(owner.data.materials[0]))
    new = bpy.data.objects.new(name, mesh)
    for collection in owner.users_collection:
        collection.objects.link(new)
    width = {"width": round(float(np.median(thick)), 6)} if np.median(thick) > 0 else {}
    new[COMPONENTS] = json.dumps({"Hair": width} | read_components(owner))
    place = owner.matrix_world.copy()
    new.parent, new.parent_type, new.parent_bone = owner.parent, owner.parent_type, owner.parent_bone
    skins = [modifier for modifier in surface.modifiers if modifier.type == "ARMATURE"] if surface else []
    if skins:
        new.parent, new.parent_type = skins[0].object, "OBJECT"
        new.modifiers.new("Armature", "ARMATURE").object = skins[0].object
        follow(new, place, strands, surface)
    elif surface:
        new.parent, new.parent_type = surface, "OBJECT"
    new.matrix_world = place
    bpy.data.objects.remove(owner)
    return True


def follow(owner, place, strands, surface):
    """Gives each strand the weights of the vertex of the surface that its root is nearest to."""
    vertices = surface.data.vertices
    tree = KDTree(len(vertices))
    for vertex in vertices:
        tree.insert(vertex.co, vertex.index)
    tree.balance()
    groups = [owner.vertex_groups.new(name=group.name) for group in surface.vertex_groups]
    way = surface.matrix_world.inverted() @ place
    for strand in strands:
        if len(strand):
            _, near, _ = tree.find(way @ owner.data.vertices[strand[0]].co)
            for of in vertices[near].groups:
                groups[of.group].add(list(strand), of.weight, "REPLACE")


def plain(material):
    """A material of the colour alone, as strands have no place for a picture."""
    made = bpy.data.materials.new(material.name)
    made.use_nodes = True
    colour, rough = material.diffuse_color, 0.5
    for node in material.node_tree.nodes if material.node_tree else ():
        by_colour = node.type != "BSDF_HAIR_PRINCIPLED" or node.parametrization == "COLOR"
        given = node.inputs.get("Base Color") or node.inputs.get("Color")
        if node.type.startswith("BSDF") and by_colour and given and not given.is_linked:
            colour = given.default_value
    shader = made.node_tree.nodes["Principled BSDF"]
    shader.inputs["Base Color"].default_value, shader.inputs["Roughness"].default_value = colour, rough
    return made


def drop_loose(mesh):
    """Takes away the edges that are in no face, which helped only to build it."""
    if not any(edge.is_loose for edge in mesh.edges):
        return
    whole = bmesh.new()
    whole.from_mesh(mesh)
    bmesh.ops.delete(whole, geom=[edge for edge in whole.edges if edge.is_wire], context="EDGES")
    whole.to_mesh(mesh)
    whole.free()


@contextmanager
def resting():
    """All rigs as they rest."""
    rigs = {rig: rig.data.pose_position for rig in bpy.data.objects if rig.type == "ARMATURE" and not rig.data.library}
    for rig in rigs:
        rig.data.pose_position = "REST"
    try:
        yield
    finally:
        for rig, position in rigs.items():
            rig.data.pose_position = position


def reveal(layer, collection):
    """Takes a collection, and those it is in, back into the view layer: collections kept as assets are often left out."""
    if layer.collection == collection or collection in layer.collection.children_recursive:
        layer.exclude = False
        for child in layer.children:
            reveal(child, collection)


def apply_modifiers(owner):
    """All but the armature's, which is the skin. Shape keys go through them one by one, and are made anew. Gives whether it
    could: a modifier may give each shape other vertices."""
    skins = [modifier for modifier in owner.modifiers if modifier.type == "ARMATURE"]
    shown = [modifier.show_viewport for modifier in skins]
    for modifier in skins:
        modifier.show_viewport = False
    old, name, keys = owner.data, owner.data.name, owner.data.shape_keys
    forms, mesh = [], None
    owner.show_only_shape_key = bool(keys)
    # A lattice or a hook goes along with the pose, and the skin is to be as it rests.
    with resting():
        for index, key in enumerate(keys.key_blocks if keys else [None]):
            if key:
                owner.active_shape_key_index = index
                muted, key.mute = key.mute, False
            depsgraph = bpy.context.evaluated_depsgraph_get()
            made = bpy.data.meshes.new_from_object(
                owner.evaluated_get(depsgraph), preserve_all_data_layers=True, depsgraph=depsgraph
            )
            if key:
                key.mute = muted
                places = np.empty(len(made.vertices) * 3, dtype=np.float32)
                made.vertices.foreach_get("co", places)
                forms.append(places)
            if mesh is None:
                mesh = made
            else:
                bpy.data.meshes.remove(made)
    owner.show_only_shape_key = False
    for modifier, show in zip(skins, shown):
        modifier.show_viewport = show
    if len({len(places) for places in forms}) > 1:
        bpy.data.meshes.remove(mesh)
        return False
    for modifier in [modifier for modifier in owner.modifiers if modifier not in skins]:
        owner.modifiers.remove(modifier)
    owner.data = mesh
    if keys:
        renew_keys(owner, keys, forms)
    if not old.users:
        old.name = ""
    mesh.name = name
    return True


def renew_keys(owner, old, forms):
    """Shape keys like the old ones, with their drivers and action, on a mesh that has none."""
    for key, places in zip(old.key_blocks, forms):
        new = owner.shape_key_add(name=key.name, from_mix=False)
        new.slider_min, new.slider_max, new.value, new.mute = key.slider_min, key.slider_max, key.value, key.mute
        new.data.foreach_set("co", places)
    keys = owner.data.shape_keys
    for key in old.key_blocks:
        keys.key_blocks[key.name].relative_key = keys.key_blocks[key.relative_key.name]
    # An action finds them by their name.
    name, old.name = old.name, "Old"
    keys.name = name
    if moved := old.animation_data:
        moves = keys.animation_data_create()
        for driver in moved.drivers:
            moves.drivers.from_existing(src_driver=driver)
        if moved.action:
            moves.action, moves.action_slot = moved.action, moved.action_slot


def read_components(owner):
    components = json.loads(owner.get(COMPONENTS, "{}"))
    if not isinstance(components, dict):
        raise ValueError("they must be an object, by name")
    return components


def tidy(gltf):
    """The engine's components as JSON, and nothing of the add-on's own properties."""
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


def one_map(gltf):
    """A primitive whose material looks at one map of its surface has that alone, as the first: the engine works its tangents
    out from the first. A baked material has its own."""
    for index, material in enumerate(gltf.get("materials", [])):
        looks = list(textures_of(material))
        first, *others = {look.get("texCoord", 0) for look in looks} or {None}
        if others or first is None:
            continue
        for look in looks:
            look.pop("texCoord", None)
        for shape in [shape for mesh in gltf["meshes"] for shape in mesh["primitives"] if shape.get("material") == index]:
            attributes = shape["attributes"]
            chosen = attributes[f"TEXCOORD_{first}"]
            rest = {name: accessor for name, accessor in attributes.items() if not name.startswith("TEXCOORD_")}
            shape["attributes"] = {**rest, "TEXCOORD_0": chosen}


def textures_of(part):
    """The places in a material that name a texture."""
    if isinstance(part, dict):
        if isinstance(part.get("index"), int):
            yield part
        for below in part.values():
            yield from textures_of(below)


def moments_of(scene):
    """What happens in each action by its pose markers, in seconds from its first frame."""
    second = scene.render.fps / scene.render.fps_base
    return {
        action.name: [
            {"name": marker.name, "seconds": (marker.frame - action.frame_range[0]) / second}
            for marker in sorted(action.pose_markers, key=lambda marker: marker.frame)
            if action.frame_range[0] <= marker.frame <= action.frame_range[1]
        ]
        for action in bpy.data.actions
    }


def finish(data, rigs, moments):
    """The .glb as the engine wants it, from the one of Blender's exporter."""
    size, _ = struct.unpack_from("<II", data, 12)
    gltf = json.loads(data[20 : 20 + size])
    tidy(gltf)
    for animation in gltf.get("animations", []):
        if events := moments.get(animation["name"]):
            animation.setdefault("extras", {})[COMPONENTS] = {"events": events}
    one_map(gltf)
    blob = skeleton.hang(gltf, data[28 + size :], rigs)
    text = json.dumps(gltf, ensure_ascii=False, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    chunks = struct.pack("<I4s", len(text), b"JSON") + text
    if blob:
        chunks += struct.pack("<I4s", len(blob), b"BIN\0") + blob
    return struct.pack("<4sII", b"glTF", 2, 12 + len(chunks)) + chunks


def write(file):
    """Exports one file. Gives its row of the report."""
    row = {"path": f"assets/{file.path}", "from": file.source, "state": "failed", "warnings": [], "baked": []}
    try:
        if not objects_of(file):
            raise Trouble("there is nothing in it")
        with bpy.context.temp_override(scene=file.scene, view_layer=file.scene.view_layers[0]):
            row["warnings"].extend(prepare(file))
            meshes = [owner for owner in objects_of(file) if owner.type == "MESH"]
            for line, is_baked in bake(meshes, file.scene.locus_export.bake_size):
                row["baked" if is_baked else "warnings"].append(line)
            row["warnings"] = list(dict.fromkeys(row["warnings"]))
            rigs = {owner.name: skeleton_of(owner) for owner in objects_of(file) if owner.type == "ARMATURE"}
            with tempfile.TemporaryDirectory() as directory:
                made = Path(directory, "made.glb")
                chosen = {"collection": file.collection.name} if file.collection else {}
                bpy.ops.export_scene.gltf(filepath=str(made), **chosen, **OPTIONS)
                data = finish(made.read_bytes(), rigs, moments_of(file.scene))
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
