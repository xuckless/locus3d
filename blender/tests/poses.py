"""Where Blender has the bones that deform, in every fourth frame of every action. Runs in Blender, on a file of
character.py: poses.py -- <file.json>."""

import json
import sys

import bpy

rig, body = bpy.data.objects["rig"], bpy.data.objects["Body"]
bones = [bone for bone in rig.pose.bones if bone.bone.use_deform]
found = {}
for action in bpy.data.actions:
    for owner in (rig, body.data.shape_keys):
        owner.animation_data.action = action
    for bone in rig.pose.bones:
        bone.matrix_basis.identity()
    first, last = map(int, action.frame_range)
    found[action.name] = {}
    for frame in range(first, last + 1, 4):
        bpy.context.scene.frame_set(frame)
        found[action.name][frame - first] = {bone.name: list((rig.matrix_world @ bone.matrix).translation) for bone in bones}
with open(sys.argv[-1], "w") as file:
    json.dump(found, file)
