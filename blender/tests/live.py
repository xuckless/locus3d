"""The live link inside Blender, with a real engine that runs in the project. Runs in Blender: live.py -- <project> <package>.
What is moved is where the next save then has it."""

import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Quaternion

project, package = map(Path, sys.argv[sys.argv.index("--") + 1 :])
sys.path.append(str(package))
import locus_blender
from locus_blender import live
from locus_blender import project as projects

locus_blender.register()
bpy.ops.wm.read_factory_settings(use_empty=True)
of = bpy.data.objects
manager = bpy.context.window_manager
blend = project / "art" / "link.blend"
engine = projects.engine_socket(project)


def add(name, data=None, parent=None, at=(0, 0, 0)):
    owner = of.new(name, data)
    bpy.context.scene.collection.objects.link(owner)
    owner.location, owner.parent = at, parent
    return owner


def do(what, **arguments):
    return projects.ask(engine, {"do": what, **arguments}, 60)


def save():
    bpy.ops.wm.save_as_mainfile(filepath=str(blend))
    assert not locus_blender.failures(locus_blender.Exporting.report), locus_blender.Exporting.report


def settle():
    """What Blender's timer does; a Blender without a window has none."""
    bpy.context.view_layer.update()
    while live.pump() is not None:
        pass


def there():
    return {entity["name"]: entity["components"]["Transform"] for entity in do("query", fetch=["Transform"])}


def is_same(some, other):
    return all(
        live.is_near(*((of[part]["translation"], of[part]["rotation"], of[part]["scale"]) for of in (some, other)))
        for part in some
    )


mesh = bpy.data.meshes.new("Plane")
mesh.from_pydata([(0, 0, 0), (1, 0, 0), (0, 1, 0)], [], [(0, 1, 2)])
table = add("Table", mesh, at=(1, 2, 3))
cup = add("Cup", mesh, table, at=(0, 0, 1))
bpy.context.view_layer.update()
# As Ctrl+P sets it: the cup stays where it was.
cup.matrix_parent_inverse = table.matrix_world.inverted()
lamp = add("Lamp", bpy.data.lights.new("Lamp", "SPOT"), at=(0, 0, 5))
add("Shade", mesh, lamp, at=(0, 0, -1))
camera = add("Camera", bpy.data.cameras.new("Camera"), at=(0, -9, 2))
add("Hood", mesh, camera, at=(0, 1, 0))
rig = add("Rig", bpy.data.armatures.new("Rig"))
bpy.context.view_layer.objects.active = rig
bpy.ops.object.mode_set(mode="EDIT")
rig.data.edit_bones.new("Bone").tail = (0, 0, 1)
bpy.ops.object.mode_set(mode="OBJECT")
skin = add("Skin", mesh, rig)
skin.modifiers.new("Armature", "ARMATURE").object = rig
skin.vertex_groups.new(name="Bone").add([0, 1, 2], 1, "REPLACE")
parts = bpy.data.collections.new("Parts")
parts.objects.link(of.new("Part", mesh))
parts.instance_offset = (1, 2, 3)
group = add("Group")
group.instance_type, group.instance_collection = "COLLECTION", parts
save()

do("new_scene")
do("spawn", components={"Model": "models/link.glb"})
do("save", path=str(project / "world.bsn"))
before = there()
revision = do("status")["revision"]


def move(name, place):
    of[name].matrix_basis = place


turned = Matrix.LocRotScale((3, -4, 5), Quaternion((0.5, 0.1, -0.7, 0.3)).normalized(), (2, 0.5, 1.5))
table.location.x = 7
settle()
assert (is_same(there(), before), do("status")["revision"]) == (True, revision), "off until it is turned on"
manager.locus_live = True
settle()
assert there()["Table"]["translation"] == [7, 3, -2], "what was moved before is shown at once"
table.location.x = 1
settle()
assert is_same(there(), before), "back again"

for name, place in [
    ("Table", turned),
    ("Cup", turned),
    ("Table", Matrix.LocRotScale((0, 1, 0), None, (-1, 1, 1))),
    ("Lamp", turned),
    ("Shade", turned),
    ("Camera", turned),
    ("Hood", turned),
    ("Group", turned),
    ("Rig", Matrix.Translation((4, 5, 6))),
]:
    move(name, place)
    settle()
    shown = there()
    # A camera is no node, and what is below it stands by itself.
    seen = {"Camera": "Hood"}.get(name, name)
    assert not is_same({seen: shown[seen]}, {seen: before[seen]}), name
    assert not do("status")["unsaved"], "it is no edit"
    save()
    settle()
    assert is_same(shown, there()), (name, shown, there())
    assert live.Link.told and not any(live.Link.told.values()), "the file has it now"
    before = there()

# Many moves without an answer in between are one message.
revision = do("status")["revision"]
for step in range(100):
    table.location.x = step
    bpy.context.view_layer.update()
settle()
assert (there()["Table"]["translation"][0], do("status")["revision"]) == (99, revision + 1)
manager.locus_live = False
assert is_same(there(), before), "without the link the engine shows the file"

manager.locus_live = True
settle()
assert there()["Table"]["translation"][0] == 99
bpy.ops.wm.open_mainfile(filepath=str(blend))
settle()
assert is_same(there(), before), "another .blend"

do("quit")
while projects.engine_socket(project):
    pass
bpy.data.objects["Table"].location.x = 3
settle()
assert live.Link.line is None
locus_blender.unregister()
print("all right", file=sys.stderr)
