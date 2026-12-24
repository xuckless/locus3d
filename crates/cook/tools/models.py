"""Makes the models that crates/cook/README.md measures, into the directory named after "--".

blender --background --factory-startup --python models.py -- <directory>
"""

import sys

import bpy
import numpy as np

# How a texture is stored in the file, and how its pixels come from noise.
MAPS = {
    "colour": lambda n: (0.3 + 0.5 * n[0], 0.25 + 0.4 * n[1], 0.2 + 0.3 * n[2]),
    "rough": lambda n: (np.ones_like(n[0]), 0.3 + 0.6 * n[0], (n[1] > 0.6) * 1.0),
    "normal": lambda n: normal(n[0]),
}
# name: (materials, texture size, format of the textures, meshes, rings of each sphere)
MODELS = {
    "statue": (1, 4096, "AUTO", 1, 350),
    "hall": (8, 2048, "JPEG", 64, 90),
    "scan": (0, 0, "AUTO", 8, 250),
}


def noise(size, seed):
    """Between 0 and 1, with detail at every scale, as photographs have."""
    random = np.random.default_rng(seed)
    total, weight = np.zeros((size, size), np.float32), 1.0
    for power in range(2, int(np.log2(size)) + 1):
        cells = 2**power
        grid = random.random((cells + 1, cells + 1), np.float32)
        at = np.linspace(0, cells, size, endpoint=False, dtype=np.float32)
        low = at.astype(int)
        part = at - low
        rows = grid[low] * (1 - part[:, None]) + grid[low + 1] * part[:, None]
        total += weight * (rows[:, low] * (1 - part) + rows[:, low + 1] * part)
        weight *= 0.6
    return (total - total.min()) / (total.max() - total.min())


def normal(height):
    strength = height.shape[0] / 60
    dy, dx = np.gradient(height * strength)
    length = np.sqrt(dx * dx + dy * dy + 1)
    return tuple(0.5 + 0.5 * axis / length for axis in (-dx, -dy, np.ones_like(dx)))


def image(kind, size, seed):
    pixels = np.ones((size, size, 4), np.float32)
    for channel, values in enumerate(MAPS[kind]([noise(size, seed * 3 + n) for n in range(3)])):
        pixels[..., channel] = values
    made = bpy.data.images.new(f"{kind}{seed}", size, size)
    if kind != "colour":
        made.colorspace_settings.name = "Non-Color"
    made.pixels.foreach_set(pixels.ravel())
    made.pack()
    return made


def material(size, seed):
    made = bpy.data.materials.new(f"Material{seed}")
    made.use_nodes = True
    nodes, links = made.node_tree.nodes, made.node_tree.links
    surface = nodes["Principled BSDF"]
    textures = {}
    for kind in MAPS:
        textures[kind] = nodes.new("ShaderNodeTexImage")
        textures[kind].image = image(kind, size, seed)
    links.new(textures["colour"].outputs["Color"], surface.inputs["Base Color"])
    parts = nodes.new("ShaderNodeSeparateColor")
    links.new(textures["rough"].outputs["Color"], parts.inputs["Color"])
    links.new(parts.outputs["Green"], surface.inputs["Roughness"])
    links.new(parts.outputs["Blue"], surface.inputs["Metallic"])
    bumps = nodes.new("ShaderNodeNormalMap")
    links.new(textures["normal"].outputs["Color"], bumps.inputs["Color"])
    links.new(bumps.outputs["Normal"], surface.inputs["Normal"])
    return made


def main(directory):
    for name, (materials, size, format, meshes, rings) in MODELS.items():
        bpy.ops.wm.read_factory_settings(use_empty=True)
        looks = [material(size, seed) for seed in range(materials)]
        for number in range(meshes):
            place = (3 * (number % 8), 3 * (number // 8), 0)
            bpy.ops.mesh.primitive_uv_sphere_add(segments=rings * 2, ring_count=rings, location=place)
            sphere = bpy.context.object
            sphere.name = f"Part{number}"
            bpy.ops.object.shade_smooth()
            if looks:
                sphere.data.materials.append(looks[number % materials])
        bpy.ops.export_scene.gltf(filepath=f"{directory}/{name}.glb", export_image_format=format)


main(sys.argv[sys.argv.index("--") + 1])
