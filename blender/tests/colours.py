"""The size of a picture and its most frequent colours. Runs in Blender: colours.py -- <picture> <file.json>."""

import json
import sys
from collections import Counter

import bpy

picture, out = sys.argv[-2:]
image = bpy.data.images.load(picture)
levels = [round(level * 255) for level in image.pixels]
colours = Counter(bytes(levels[at : at + 3]).hex() for at in range(0, len(levels), 4))
with open(out, "w") as file:
    json.dump({"size": list(image.size), "most": [colour for colour, _ in colours.most_common(8)]}, file)
