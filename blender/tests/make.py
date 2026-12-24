"""Makes the .blend files of the tests. Runs in Blender: make.py -- <case> <file.blend>. The cases are the functions."""

import json
import math
import os
import sys

import bpy

context = bpy.context


def mesh(name, collection=None, size=2.0, at=(0, 0, 0)):
    bpy.ops.mesh.primitive_cube_add(size=size, location=at)
    made = context.object
    made.name = made.data.name = name
    if collection:
        for old in made.users_collection:
            old.objects.unlink(made)
        collection.objects.link(made)
    return made


def collection(name, is_asset=True, parent=None):
    made = bpy.data.collections.new(name)
    (parent or context.scene.collection).children.link(made)
    if is_asset:
        made.asset_mark()
    return made


def everything():
    """One of each thing that has to come through."""
    crate = mesh("Crate", size=2.0, at=(1, 2, 3))
    crate.scale = (1, 2, 3)
    crate.rotation_euler = (0, 0, math.pi / 2)
    crate["hit_points"] = 5
    crate["loot"] = {"gold": 3, "of": "the king"}
    crate["locus"] = json.dumps({"RigidBody": "Dynamic", "Solid": {"Of": {"Cuboid": {"size": [2, 6, 4]}}}})
    mesh("Lid", at=(0, 0, 1)).parent = crate
    round_ = mesh("Round")
    round_.modifiers.new("Subdivision", "SUBSURF").levels = 2
    round_["locus"] = json.dumps({"Script": {"file": "scripts/coin.ts"}})

    flag = mesh("Flag")
    flag.vertex_groups.new(name="Pole").add(range(4), 0.5, "REPLACE")
    flag["locus"] = json.dumps({"Mass": 1})
    flag.modifiers.new("Cloth", "CLOTH").settings.vertex_group_mass = "Pole"

    data = bpy.data.armatures.new("Rig")
    rig = bpy.data.objects.new("Rig", data)
    context.scene.collection.objects.link(rig)
    context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    lower, upper = data.edit_bones.new("Lower"), data.edit_bones.new("Upper")
    lower.head, lower.tail = (0, 0, 0), (0, 0, 1)
    upper.head, upper.tail, upper.parent = (0, 0, 1), (0, 0, 2), lower
    bpy.ops.object.mode_set(mode="OBJECT")
    data.bones["Upper"]["locus"] = json.dumps({"Solid": {"Of": {"Capsule": {"radius": 0.1, "length": 0.8}}}})

    body = mesh("Body")
    body.shape_key_add(name="Basis")
    body.shape_key_add(name="Smile").data[0].co.x += 1
    for bone, weight in (("Lower", 1.0), ("Upper", 0.5)):
        body.vertex_groups.new(name=bone).add(range(8), weight, "REPLACE")
    body.modifiers.new("Armature", "ARMATURE").object = rig
    body.parent = rig

    curves = bpy.data.hair_curves.new("Tuft")
    curves.add_curves([4, 3])
    for index, point in enumerate(curves.points):
        point.position = (index // 4, 0, 1 + index * 0.1)
        point.radius = 0.001
    curves.surface = body
    paint = bpy.data.materials.new("Red")
    paint.use_nodes = True
    paint.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (1, 0, 0, 1)
    curves.materials.append(paint)
    context.scene.collection.objects.link(bpy.data.objects.new("Tuft", curves))

    rig.animation_data_create()
    bone = rig.pose.bones["Upper"]
    bone.rotation_mode = "XYZ"
    for name, angle in (("Walk", 1.0), ("Wave", 2.0)):
        action = bpy.data.actions.new(name)
        action.use_fake_user = True
        rig.animation_data.action = action
        for frame, turn in ((1, 0.0), (25, angle)):
            bone.rotation_euler.x = turn
            bone.keyframe_insert("rotation_euler", frame=frame)


def yard():
    """For a running engine: a ground with an animation, and a crate over it that falls."""
    ground = mesh("Ground", size=1.0, at=(0, 0, -0.5))
    ground.scale = (20, 20, 1)
    ground["locus"] = json.dumps({"RigidBody": "Static", "Solid": "AsSeen"})
    crate = mesh("Crate", size=1.0, at=(2, -3, 4))
    crate["locus"] = json.dumps({"RigidBody": "Dynamic", "Solid": "AsSeen"})
    ground.animation_data_create().action = bpy.data.actions.new("Wave")
    for frame, turn in ((1, 0.0), (25, 1.0)):
        ground.rotation_euler.z = turn
        ground.keyframe_insert("rotation_euler", frame=frame)
    context.scene.frame_set(1)


def character():
    from character import make

    make()


def strider():
    """One whose walk moves its root."""
    from character import make, stride

    make({"Stride": stride})


def materials():
    """One of glTF's own, one that is not, on two meshes and beside another, and what can't come over."""
    context.scene.locus_export.bake_size = 64

    def material(name, kind="ShaderNodeBsdfPrincipled"):
        made = bpy.data.materials.new(name)
        tree = made.node_tree
        for node in list(tree.nodes):
            tree.nodes.remove(node)
        surface = tree.nodes.new(kind)
        tree.links.new(surface.outputs[0], tree.nodes.new("ShaderNodeOutputMaterial").inputs["Surface"])
        return made, tree, surface

    plain, tree, surface = material("Plain")
    picture = tree.nodes.new("ShaderNodeTexImage")
    picture.image = bpy.data.images.new("Paint", 4, 4)
    picture.image.pixels = [0.0, 0.0, 1.0, 1.0] * 16
    picture.image.pack()
    tree.links.new(picture.outputs[0], surface.inputs["Base Color"])

    rough, tree, surface = material("Rough")
    surface.inputs["Metallic"].default_value = 0.25
    place, split = tree.nodes.new("ShaderNodeNewGeometry"), tree.nodes.new("ShaderNodeSeparateXYZ")
    step, bump = tree.nodes.new("ShaderNodeMath"), tree.nodes.new("ShaderNodeBump")
    step.operation = "GREATER_THAN"
    step.inputs[1].default_value = 0.0
    tree.links.new(place.outputs["Position"], split.inputs[0])
    tree.links.new(split.outputs["Z"], step.inputs[0])
    tree.links.new(step.outputs[0], surface.inputs["Roughness"])
    # Red above, green below.
    ramp = tree.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].color, ramp.color_ramp.elements[1].color = (0, 1, 0, 1), (1, 0, 0, 1)
    tree.links.new(step.outputs[0], ramp.inputs[0])
    tree.links.new(ramp.outputs[0], surface.inputs["Base Color"])
    noise = tree.nodes.new("ShaderNodeTexNoise")
    bump.inputs["Distance"].default_value = 1.0
    tree.links.new(noise.outputs[0], bump.inputs["Height"])
    tree.links.new(bump.outputs[0], surface.inputs["Normal"])
    tree.links.new(noise.outputs[0], surface.inputs["Coat Weight"])

    toon, _, _ = material("Toon", "ShaderNodeBsdfToon")
    for name, covers in (("Rock", [rough, plain]), ("Stone", [rough]), ("Doll", [toon]), ("Wall", [plain])):
        made = mesh(name)
        for cover in covers:
            made.data.materials.append(cover)
        made.data.polygons[0].material_index = len(covers) - 1


def studio():
    """What characters of a film studio have, and the simple ones here don't."""
    context.scene.locus_export.bake_size = 16
    # Half of it is modelled, and a shape key closes it.
    lashes = mesh("Lashes", size=1.0)
    for corner in lashes.data.vertices:
        corner.co.x += 2
    lashes.shape_key_add(name="Basis")
    closed = lashes.shape_key_add(name="Blink")
    for point in closed.data:
        point.co.z -= 1
    lashes.modifiers.new("Mirror", "MIRROR")
    keys = lashes.data.shape_keys
    keys.animation_data_create().action = bpy.data.actions.new("Wink")
    for frame, value in ((1, 0.0), (25, 1.0)):
        closed.value = value
        closed.keyframe_insert("value", frame=frame)
    # Closes as the lashes are moved.
    closed_too = mesh("Lid")
    closed_too.shape_key_add(name="Basis")
    closed_too.shape_key_add(name="Follow").data[0].co.x += 1
    closed_too.modifiers.new("Subdivision", "SUBSURF")
    driver = closed_too.data.shape_keys.key_blocks["Follow"].driver_add("value").driver
    driver.type, driver.expression = "SCRIPTED", "0.5"

    spare = mesh("Spare")
    spare.hide_viewport = spare.hide_render = True

    # An action that was made for another rig, with a bone that this one no longer has.
    rig = bpy.data.objects.new("Rig", bpy.data.armatures.new("Rig"))
    context.scene.collection.objects.link(rig)
    context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    for place, name in enumerate(("One", "Two", "Lost")):
        bone = rig.data.edit_bones.new(name)
        bone.head, bone.tail = (place, 0, 0), (place, 0, 1)
    bpy.ops.object.mode_set(mode="OBJECT")
    action = bpy.data.actions.new("Sneer")
    action.use_fake_user = True
    rig.animation_data_create().action = action
    for bone in rig.pose.bones:
        for frame in (1, 25):
            bone.location.y = frame / 25
            bone.keyframe_insert("location", frame=frame)
    action.slots[0].name_display = "Another"
    rig.animation_data.action = None
    bpy.ops.object.mode_set(mode="EDIT")
    rig.data.edit_bones.remove(rig.data.edit_bones["Lost"])
    bpy.ops.object.mode_set(mode="OBJECT")
    lashes.parent = rig

    # A leg in pieces: only the controls of its rig would hold it together.
    leg = bpy.data.objects.new("Leg", bpy.data.armatures.new("Leg"))
    context.scene.collection.objects.link(leg)
    context.view_layer.objects.active = leg
    bpy.ops.object.mode_set(mode="EDIT")
    for name, *ends in (("Foot", (0, 0, 0.1), (0, -0.2, 0)), ("Shin", (0, 0, 1), (0, 0, 0.1)), ("Thigh", (0, 0, 2), (0, 0, 1)), ("Pocket", (0.2, 0, 1.6), (0.2, 0, 1.55))):
        bone = leg.data.edit_bones.new(name)
        bone.head, bone.tail = ends
    bpy.ops.object.mode_set(mode="OBJECT")
    trousers = mesh("Trousers")
    trousers.modifiers.new("Armature", "ARMATURE").object = leg
    for name in ("Thigh", "Shin", "Foot"):
        trousers.vertex_groups.new(name=name).add(range(8), 0.3, "REPLACE")

    def material(name):
        made = bpy.data.materials.new(name)
        mesh(name).data.materials.append(made)
        nodes, links = made.node_tree.nodes, made.node_tree.links
        return nodes, links, nodes["Principled BSDF"], nodes["Material Output"]

    nodes, links, _, output = material("Cornea")
    both = nodes.new("ShaderNodeAddShader")
    for socket, kind in zip(both.inputs, ("ShaderNodeBsdfRefraction", "ShaderNodeBsdfAnisotropic")):
        links.new(nodes.new(kind).outputs[0], socket)
    links.new(both.outputs[0], output.inputs["Surface"])

    nodes, links, surface, output = material("Veil")
    mix = nodes.new("ShaderNodeMixShader")
    mix.inputs[0].default_value = 0.25
    links.new(nodes.new("ShaderNodeBsdfTransparent").outputs[0], mix.inputs[1])
    links.new(surface.outputs[0], mix.inputs[2])
    links.new(mix.outputs[0], output.inputs["Surface"])

    nodes, links, surface, output = material("Hair")
    surface.inputs["Base Color"].default_value = (1, 0, 0, 1)
    surface.inputs["Anisotropic"].default_value = 1.0
    output.target = "CYCLES"
    other = nodes.new("ShaderNodeOutputMaterial")
    other.target = "EEVEE"
    links.new(nodes.new("ShaderNodeBsdfPrincipled").outputs[0], other.inputs["Surface"])

    nodes, links, surface, _ = material("Skin")
    picture = nodes.new("ShaderNodeTexImage")
    picture.image = bpy.data.images.new("Tiles", 4, 4, tiled=True)
    picture.image.tiles.new(1002)
    links.new(picture.outputs[0], surface.inputs["Base Color"])
    # On a map that the baked pictures are not on.
    links.new(picture.outputs[0], surface.inputs["Specular Tint"])


def assets():
    """Two marked collections, one of them left out of the view, and what goes nowhere."""
    mesh("Loose")
    tree = collection("Tree")
    mesh("Trunk", tree)
    mesh("Leaf", collection("Leaves", False, tree))
    mesh("Rock", collection("Rock #1", True, collection("Kept", False)))
    kept = context.view_layer.layer_collection.children["Kept"]
    kept.exclude = True


def plain():
    mesh("Thing")


def two_scenes():
    mesh("First")
    context.scene.name = "Day"
    night = bpy.data.scenes.new("Night")
    night.collection.objects.link(bpy.data.objects.new("Second", None))


def nothing():
    pass


def same_names():
    mesh("A", collection("Tree?"))
    mesh("B", collection("tree!"))


def outside():
    mesh("Thing")
    context.scene.locus_export.folder = "../../elsewhere"


def lost_project():
    mesh("Thing")
    context.scene.locus_export.project = "//gone"


def bad_components():
    mesh("Thing")["locus"] = "{not json"


def odd():
    """Goes out, with something to say about each."""
    context.scene.unit_settings.scale_length = 0.01
    thing = mesh("Thing")
    thing["locus"] = json.dumps({"RigidBdy": "Dynamic", "Lens": {"fov": "wide"}, "Solid": "Off", "Name": "Me"})
    thing.shape_key_add(name="Basis")
    # Two corners in one place, which the modifier makes one.
    flat = thing.shape_key_add(name="Flat")
    flat.data[0].co = flat.data[1].co
    thing.modifiers.new("Weld", "WELD")
    image = bpy.data.images.new("Lost", 4, 4)
    image.source, image.filepath = "FILE", "//lost.png"
    image.use_fake_user = True


def main():
    case, path, package = sys.argv[sys.argv.index("--") + 1 :]
    sys.path += [package, os.path.dirname(__file__)]
    from locus_blender import export

    export.register()
    for thing in list(bpy.data.objects):
        bpy.data.objects.remove(thing)
    for old in list(bpy.data.collections):
        bpy.data.collections.remove(old)
    globals()[case]()
    bpy.ops.wm.save_as_mainfile(filepath=path)


main()
