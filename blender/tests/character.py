"""A character as an animator hands it over: a body on a control rig made with Rigify, moved by its controls alone. Runs in
Blender."""

import json
import math

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector

# How thick the body is around the deform bones, by how their names begin. The rest of them move it, but are not seen.
THICK = {
    "spine": 0.125,
    "spine.004": 0.05,
    "spine.005": 0.05,
    "spine.006": 0.095,
    "shoulder": 0.06,
    "upper_arm": 0.052,
    "forearm": 0.043,
    "hand": 0.035,
    "thigh": 0.085,
    "shin": 0.058,
    "foot": 0.042,
    "toe": 0.035,
}
SIDES = {".L": 1, ".R": -1}


def rigged():
    """Rigify's human from its own bone template: about 35 bones that deform, and 190 that control them."""
    bpy.ops.preferences.addon_enable(module="rigify")
    from rigify.generate import generate_rig
    from rigify.metarigs.Basic import basic_human

    template = bpy.data.objects.new("metarig", bpy.data.armatures.new("metarig"))
    bpy.context.scene.collection.objects.link(template)
    bpy.context.view_layer.objects.active = template
    bpy.ops.object.mode_set(mode="EDIT")
    basic_human.create(template)
    bpy.ops.object.mode_set(mode="OBJECT")
    generate_rig(bpy.context, template)
    return bpy.data.objects["rig"]


def body_around(rig):
    """One skin around the bones, weighted by Blender."""
    form = bmesh.new()
    for bone in (bone for bone in rig.data.bones if bone.use_deform):
        name = bone.name.removeprefix("DEF-")
        radius = THICK.get(name) or THICK.get(name.split(".")[0])
        if not radius:
            continue
        for step in range(9):
            at = bone.head_local.lerp(bone.tail_local, step / 8)
            bmesh.ops.create_icosphere(form, subdivisions=2, radius=radius, matrix=Matrix.Translation(at))
    mesh = bpy.data.meshes.new("Body")
    form.to_mesh(mesh)
    form.free()
    body = bpy.data.objects.new("Body", mesh)
    bpy.context.scene.collection.objects.link(body)
    bpy.context.view_layer.objects.active = body
    remesh = body.modifiers.new("Remesh", "REMESH")
    remesh.voxel_size, remesh.use_smooth_shade = 0.025, True
    body.modifiers.new("Smooth", "SMOOTH").iterations = 6
    for modifier in list(body.modifiers):
        bpy.ops.object.modifier_apply(modifier=modifier.name)
    bpy.ops.object.select_all(action="DESELECT")
    body.select_set(True)
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.parent_set(type="ARMATURE_AUTO")
    return body


# What covers the bones; the rest is bare.
CLOTHES = {
    "Shirt": ("spine", "spine.001", "spine.002", "spine.003", "shoulder", "breast", "upper_arm"),
    "Trousers": ("pelvis", "thigh", "shin"),
}
COLOURS = {"Skin": (0.8, 0.5, 0.35, 1), "Shirt": (0.1, 0.25, 0.6, 1), "Trousers": (0.08, 0.08, 0.1, 1)}


def dress(body):
    for name, colour in COLOURS.items():
        material = bpy.data.materials.new(name)
        material.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = colour
        body.data.materials.append(material)
    # Stripes that go around the body: glTF has nothing for them.
    tree = bpy.data.materials["Shirt"].node_tree
    place, stripes, ramp = (tree.nodes.new(f"ShaderNode{kind}") for kind in ("TexCoord", "TexWave", "ValToRGB"))
    stripes.bands_direction, stripes.inputs["Scale"].default_value = "Z", 3.0
    ramp.color_ramp.interpolation = "CONSTANT"
    ramp.color_ramp.elements[0].color, ramp.color_ramp.elements[1].color = COLOURS["Shirt"], (0.75, 0.75, 0.7, 1)
    ramp.color_ramp.elements[1].position = 0.6
    tree.links.new(place.outputs["Object"], stripes.inputs["Vector"])
    tree.links.new(stripes.outputs["Color"], ramp.inputs[0])
    tree.links.new(ramp.outputs[0], tree.nodes["Principled BSDF"].inputs["Base Color"])
    bpy.context.scene.locus_export.bake_size = 512
    for face in body.data.polygons:
        heaviest = max(body.data.vertices[face.vertices[0]].groups, key=lambda group: group.weight)
        bone = body.vertex_groups[heaviest.group].name.removeprefix("DEF-")
        names = (bone, bone.split(".")[0] if not bone.startswith("spine") else bone)
        cover = (cover for cover, bones in CLOTHES.items() if any(name in bones for name in names))
        face.material_index = list(COLOURS).index(next(cover, "Skin"))


def shape_keys(body):
    """Grin is still; Breathe is to be animated."""
    body.shape_key_add(name="Basis")
    grin, breathe = body.shape_key_add(name="Grin"), body.shape_key_add(name="Breathe")
    grin.value = 0
    for index, vertex in enumerate(body.data.vertices):
        x, y, z = vertex.co
        if z > 1.6:
            grin.data[index].co.x = x * 1.3
        if 1.1 < z < 1.4 and y < 0:
            breathe.data[index].co.y = y - 0.05


# How far controls of the legs turn about X, Y and Z, in degrees. The knee is a hinge.
LIMITS = {"thigh_fk": ((-100, 30), (-30, 30), (-40, 40)), "shin_fk": ((0, 140), (0, 0), (0, 0))}


def physics(rig):
    """What a ragdoll's leg is made from, and what the walk pushes things with."""
    for side in SIDES:
        for control, limits in LIMITS.items():
            constraint = rig.pose.bones[control + side].constraints.new("LIMIT_ROTATION")
            constraint.owner_space = "LOCAL"
            for axis, (least, most) in zip("xyz", limits):
                setattr(constraint, f"use_limit_{axis}", True)
                setattr(constraint, f"min_{axis}", math.radians(least))
                setattr(constraint, f"max_{axis}", math.radians(most))
        capsule = {"Capsule": {"radius": 0.06, "length": 0.1}}
        solid = {"At": {"shape": capsule, "center": [0, 0.11, 0]}}
        rig.data.bones[f"DEF-thigh{side}"]["locus"] = json.dumps({"RigidBody": "Kinematic", "Solid": solid, "Mass": 8})


def turn(axis, degrees):
    return Quaternion(axis, math.radians(degrees))


def key(rig, control, frame, move=(0, 0, 0), rotation=Quaternion()):
    """Keys a control, told in the axes of the world: -Y is the front."""
    bone = rig.pose.bones[control]
    rest = bone.bone.matrix_local.to_quaternion()
    bone.rotation_mode = "QUATERNION"
    bone.location = rest.inverted() @ Vector(move)
    bone.rotation_quaternion = rest.inverted() @ rotation @ rest
    bone.keyframe_insert("location", frame=frame)
    bone.keyframe_insert("rotation_quaternion", frame=frame)


def walk(rig, body):
    """A second at 24 frames. Feet by IK, arms by FK, as the switches of the rig are set."""
    for frame in range(1, 26, 3):
        phase = (frame - 1) / 24 * math.tau
        key(rig, "torso", frame, (0.015 * math.sin(phase), 0, -0.04 + 0.02 * math.cos(2 * phase)))
        key(rig, "chest", frame, rotation=turn((0, 0, 1), 6 * math.cos(phase)))
        for side, sign in SIDES.items():
            ahead, up = math.cos(phase) * sign, math.sin(phase) * -sign
            # A foot that is down goes back as fast as the body gets on, 1.2 m in the second, or it would slide.
            along = math.cos(phase) * sign if up > 1e-6 else 1 - 2 * ((phase / math.pi + (sign < 0)) % 2)
            key(rig, f"foot_ik{side}", frame, (0, -0.3 * along, 0.11 * max(0, up)), turn((1, 0, 0), 25 * max(0, up) - 12 * ahead))
            down = turn((0, 1, 0), 35 * sign)
            key(rig, f"upper_arm_fk{side}", frame, rotation=turn((1, 0, 0), 28 * ahead) @ down)
            key(rig, f"forearm_fk{side}", frame, rotation=turn((1, 0, 0), -20))
        shape = body.data.shape_keys.key_blocks["Breathe"]
        shape.value = 0.5 - 0.5 * math.cos(phase)
        shape.keyframe_insert("value", frame=frame)


def wave(rig, _body):
    """Not from the first frame, as actions often are not. The right hand, and the hips turned through the root."""
    for frame, up in ((10, 0), (20, 1), (25, 0.7), (30, 1), (40, 0)):
        key(rig, "root", frame, rotation=turn((0, 0, 1), 20 * up))
        key(rig, "upper_arm_fk.R", frame, rotation=turn((0, 1, 0), 100 * up))
        key(rig, "forearm_fk.R", frame, rotation=turn((0, 1, 0), 40 * up))
        key(rig, "head", frame, rotation=turn((0, 1, 0), 15 * up))


def stride(rig, body):
    """The walk again, but it gets on: 1.2 m in its second, by the root, which is to come over for that. Each foot tells
    when it comes down."""
    rig.data.bones["root"].use_deform = True
    walk(rig, body)
    for frame in (1, 25):
        key(rig, "root", frame, (0, -0.05 * (frame - 1), 0))
    curves = rig.animation_data.action.fcurve_ensure_for_datablock(rig, 'pose.bones["root"].location', index=1)
    for point in curves.keyframe_points:
        point.interpolation = "LINEAR"
    for frame in (1, 13):
        rig.animation_data.action.pose_markers.new("footstep").frame = frame


# The last one stays the one in use; the exporter alone would drop the shape keys of the others.
ACTIONS = {"Walk": walk, "Wave": wave}


def make(actions=ACTIONS):
    rig = rigged()
    body = body_around(rig)
    dress(body)
    shape_keys(body)
    physics(rig)
    for side in SIDES:
        rig.pose.bones[f"upper_arm_parent{side}"]["IK_FK"] = 1.0
    for owner in (rig, body.data.shape_keys):
        owner.animation_data_create()
    for name, animate in actions.items():
        action = bpy.data.actions.new(name)
        action.use_fake_user = True
        rig.animation_data.action = action
        body.data.shape_keys.animation_data.action = action
        animate(rig, body)
        for bone in rig.pose.bones:
            bone.matrix_basis.identity()
