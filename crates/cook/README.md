# The cooker

Turns a project's glTF files into ones that the GPU takes as they are. The source stays the truth: ids, nodes, components and bodies come from it, and a playtest gives the same result to the bit whether a model is cooked or not. What is cooked is a cache in the project's `.locus/cooked`, which may be deleted at any time.

```sh
locus cook                      # what changed, for this system
locus cook --target android     # or linux, windows
```

It prints a line of JSON for each model and each material, with `did` one of `fresh`, `cooked` and `failed`, and fails if any did. A running engine cooks the models it shows by itself, one after the other on a quarter of the machine's threads, and shows the result between two frames.

The pictures of a terrain's surfaces (`crates/engine/src/terrain/pictures.rs`) are cooked too, for every scene and cell that has a `Terrain`; of these it tells only what failed.

A cooked file is a `.glb` with the same nodes, materials and animations, so Bevy's loader reads it. It is called `.locus/cooked/<format>/<source>/<hash>.glb`; the hash is of the source, the files beside it, the settings and `VERSION` in `src/lib.rs`, which has to be raised with every change to what comes out. Only the newest version of a source is kept.

The pictures of a material file (`crates/engine/src/material.rs`) are cooked the same way, as `.ktx2` files beside one another in a directory named after the material. The engine waits for these: one of 1024 pixels takes a fraction of a second, once.

| | |
| --- | --- |
| Tangents | For meshes with a normal map and none of their own, as Blender exports them. The algorithm is the one Bevy runs while loading, and the result the same |
| Textures | KTX2 with all mips. BC7 for desktops, ASTC 4x4 for Android. Colours in sRGB, all else linear; normals have length 1 in every mip; `scale` of a normal map and `strength` of an occlusion map, which Bevy leaves out, are worked in, for materials that differ in them in a texture each; cutouts (`MASK`) keep their coverage. Those whose sides are no multiple of 4 stay uncompressed, with mips |
| Meshes | Equal corners merged; triangles in order for the vertex cache, then against overdraw; corners in the order they are fetched. Triangles that are see-through (`BLEND`) keep their order. Positions are not rounded |

| Levels | Each mesh with a third of the triangles, again and again, down to about a hundred, and how far each is from the first (meshoptimizer's own measure). The engine draws the coarsest that is less than 0.7 pixels off. The lining of a double-sided surface is left out, as it comes through once both move |
| Bones | Each mesh gets a skin of the bones that move it, and not of all that the figure has |
| Figures | All that hangs on one skin, as one more mesh of 3000 triangles at most, for a source of twice that or more: without what nobody sees, with the pictures' colours on its corners, and small bones moved by the one above. The engine shows it in place of all the parts from where it is less than 0.7 pixels off: about 40 m for a person at 1080p. `BLEND` materials are not on it, nor shapes such as a smile |

For cells that are away the engine asks for a model as something that stands still (`far::Still`): meshes of 3000 triangles at most and fewer, with the pictures' colours on their corners, and, if it is mostly leaves or has more than 300 triangles, pictures of its four sides. That is not kept, but made again in each run.

Encoders: BC7F from Basis Universal is better at normals than bc7e, the ISPC one (41 dB against 37), and worse at colours where neither can be told from the source (54 against 57). It takes half the time or less, and is built from source where bc7e comes prebuilt. For ASTC, astcenc.

## What it brings

Measured by hand on 2026-12-23: i7-14700F, RTX 5060, Linux, files in the page cache, dependencies optimised (the dev profile). The models are made by `tools/models.py` in Blender, the numbers by `cargo run -p locus-engine --example load -- <absolute path of the .glb>`, started in a project that has the model in its `assets/`. Times vary by about a tenth.

- `statue`: one mesh of 489 000 triangles, 3 PNG textures of 4096
- `hall`: 64 meshes, 2.05 million triangles, 8 materials with 3 JPEG textures of 2048 each
- `scan`: 8 meshes, 1.99 million triangles, no texture

| | statue | hall | scan |
| --- | --- | --- | --- |
| Loaded, before | 1080 ms | 2810 ms | 180 ms |
| Loaded, cooked | **230 ms** | **475 ms** | 215 ms |
| GPU memory, before | 219 MB | 478 MB | 65 MB |
| GPU memory, cooked | **84 MB** | **210 MB** | 65 MB |
| of that textures, before and cooked | 201, 67 MB | 403, 134 MB | none |
| Vertex shader runs a triangle, before and cooked | 1.01, 0.67 | 1.05, 0.67 | 1.01, 0.65 |
| On disk, source and cooked | 61, 85 MB | 53, 197 MB | 56, 56 MB |

Cooking all three takes 8 s for desktops and 10 s for Android.

What the time went to before, on one core:

| | statue | hall | scan |
| --- | --- | --- | --- |
| Tangents | 600 ms | 2070 ms | none |
| Decoding the images (the loader does it on all cores) | 360 ms | 205 ms | none |
| Reading the file and its JSON | 45 ms | 35 ms | 40 ms |

So tangents came first, then textures, then the order of the triangles, which does nothing for loading.

## What fewer bones bring

Measured by hand on 2026-12-24 on the same machine, with `examples/speed.rs` in a release build: 40 copies of Blender Studio's Rain, 23 meshes and 392 bones each, all walking, at 1920 by 1080. Other work ran beside it, so these are the best of four runs and more. Her 18 skins have 551 bones together, where each had 392.

| Milliseconds a frame | All bones | Those used |
| --- | --- | --- |
| Half of all frames are faster than | 50 | **23** |
| Taking what is drawn from the world | 6.9 | 0.7 |
| Preparing it for the GPU | 9.3 | 0.7 |

## What was left out

For phase 4 (`TODO.md`), as these numbers do not ask for it yet:

- **Zero-copy meshes** would save at most what is left of `scan`: 0.2 s for 2 million triangles, off the main thread. No frame took longer than 6 ms while a model went to the GPU. Vertices in smaller numbers would do more, as meshes are now a third of `hall`'s memory and all of `scan`'s; Bevy has `MeshCompressionArgs` for that.
- **A BVH** is what a large `Solid` now waits for. Making a body from the triangles that are seen takes 0.35 s for `statue` and 1.8 s for `hall`, on the main thread, with or without cooking. A model with that many triangles wants a simpler form as its `Solid`; if large ones become common, the BVH is the first thing to cook.
- **Meshlets** are for drawing, and nothing here measured that.

The same source gives the same bytes on the same machine, with any number of threads. astcenc picks its code by the processor, so on another one an ASTC file may differ in its last bits.
