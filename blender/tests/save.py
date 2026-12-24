"""A person's save with the add-on on. Runs in Blender: save.py -- <file.blend> <package> <Python to run before>."""

import json
import sys

import bpy

path, package, change = sys.argv[sys.argv.index("--") + 1 :]
sys.path.append(package)
import locus_blender

locus_blender.register()
bpy.ops.wm.open_mainfile(filepath=path)
exec(change, {"bpy": bpy, "json": json, "of": bpy.data.objects})
bpy.ops.wm.save_mainfile()
assert not locus_blender.failures(locus_blender.Exporting.report), locus_blender.Exporting.report
