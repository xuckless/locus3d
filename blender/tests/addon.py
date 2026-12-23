"""The add-on inside Blender: what a save does, and what the form writes. Runs in Blender: addon.py -- <project> <package>.
An engine (engine.py) runs in the project."""

import json
import os
import sys
from pathlib import Path

import bpy

project, package = map(Path, sys.argv[sys.argv.index("--") + 1 :])
sys.path.append(str(package))
import locus_blender
from locus_blender import Exporting, components

locus_blender.register()
cube = bpy.data.objects["Cube"]


def save(path):
    Exporting.report = None
    assert bpy.ops.wm.save_as_mainfile(filepath=str(path)) == {"FINISHED"}
    return Exporting.report


def owned():
    return json.loads(cube.get("locus", "{}"))


# Outside of a project nothing happens.
assert save(project.parent / "elsewhere.blend") is None

blend = project / "art" / "cube.blend"
report = save(blend)
assert [row["state"] for row in report["files"]] == ["written"], report
assert not bpy.data.is_dirty, "the export changes nothing in the open file"
model = project / "assets/models/cube.glb"
assert model.is_file()
files = locus_blender.files_of(bpy.context.scene)
assert ([file.path for file in files[0]], files[1]) == (["models/cube.glb"], None)

# The export asked the engine for its types, so the form is there.
form, names = cube.locus_form, components.State.names
of_shape = ("Of", "Capsule", "radius")
add = bpy.ops.locus.add_component
edits = [
    (lambda: add(name="RigidBody"), {"RigidBody": "Dynamic"}),
    (lambda: setattr(form, names["RigidBody", (), "choice"], "Kinematic"), {"RigidBody": "Kinematic"}),
    (lambda: bpy.ops.locus.remove_component(name="RigidBody"), {}),
    (lambda: add(name="Solid"), {"Solid": "AsSeen"}),
    (lambda: setattr(form, names["Solid", (), "choice"], "Of"), {"Solid": {"Of": {"Cuboid": {"size": [1, 1, 1]}}}}),
    (
        lambda: setattr(form, names["Solid", ("Of", "Cuboid", "size"), "vector"], (0.1, 2, 3)),
        {"Solid": {"Of": {"Cuboid": {"size": [0.1, 2, 3]}}}},
    ),
    (
        lambda: setattr(form, names["Solid", ("Of",), "choice"], "Capsule"),
        {"Solid": {"Of": {"Capsule": {"radius": 1, "length": 1}}}},
    ),
    (
        lambda: setattr(form, names["Solid", of_shape, "number"], 0.8),
        {"Solid": {"Of": {"Capsule": {"radius": 0.8, "length": 1}}}},
    ),
    (lambda: bpy.ops.locus.remove_component(name="Solid"), {}),
    (lambda: add(name="Script"), {"Script": {"file": ""}}),
    (lambda: setattr(form, names["Script", ("file",), "string"], "scripts/a.ts"), {"Script": {"file": "scripts/a.ts"}}),
    (lambda: add(name="Connections"), {"Script": {"file": "scripts/a.ts"}, "Connections": []}),
    # Half-typed.
    (
        lambda: setattr(form, names["Connections", (), "json"], '[{"signal"'),
        {"Script": {"file": "scripts/a.ts"}, "Connections": []},
    ),
    (lambda: bpy.ops.locus.remove_component(name="Connections"), {"Script": {"file": "scripts/a.ts"}}),
]
for number, (edit, expected) in enumerate(edits):
    edit()
    assert owned() == expected, (number, owned())

# Every field reads what its type has by default.
for (component, path, kind), name in names.items():
    getattr(form, name)

# A failed export does not stop the save.
cube["locus"] = "{"
good, before = model.read_bytes(), os.stat(blend).st_mtime_ns
report = save(blend)
assert "Cube" in report["files"][0]["error"], report
assert model.read_bytes() == good and os.stat(blend).st_mtime_ns > before

bpy.context.scene.locus_export.on_save = False
assert save(blend) is None

locus_blender.unregister()
assert not hasattr(bpy.types.Object, "locus_form") and not hasattr(bpy.types.Scene, "locus_export")
locus_blender.register()
print("all right", file=sys.stderr)
