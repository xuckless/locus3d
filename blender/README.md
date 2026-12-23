# locus3d in Blender

Save in Blender, and the model is in the game's `assets/`. For Blender 5.2 on Linux.

## Install

```
blender --command extension build --source-dir blender/locus_blender --output-dir /tmp
blender --command extension install-file -r user_default --enable /tmp/locus_blender-0.1.0.zip
```

## What becomes which file

The project is the nearest directory above the .blend with `scenes/` or `assets/`, or the one chosen in the panel (Properties, Scene, locus3d). The panel lists every file, where it comes from and how its last export went.

- Collections marked as assets, each: `assets/models/<collection>.glb`.
- With none marked, the whole scene: `assets/models/<name of the .blend>.glb`, and with several scenes `<name>-<scene>.glb`.

A second Blender exports the saved file in the background, so the open one neither waits nor changes, and a failure never stops a save. A file with the same content is not written again. After a rename the old file stays: delete it yourself.

One Blender unit is a metre. Z up becomes Y up, and Blender's front (-Y) becomes the engine's +Z. Modifiers are applied, except on meshes with shape keys. All actions go out by name; cameras do not.

## Without a window

```
python3 blender/locus_blender/job.py [--blender <program>] tree.blend
```

One line of JSON on stdout. Exit code 0: all files are up to date; 1: something failed; 2: wrong arguments.

## Components

Properties, Object, locus3d Components edits the engine's components by its own schemas. They are asked of the engine that runs in the project, and kept in `.locus/types.json`. Sizes are the engine's: Y is up.

They are one custom property, `locus`, so a script sets them as well:

```python
bpy.data.objects["Crate"]["locus"] = '{"RigidBody": "Dynamic", "Solid": {"Of": {"Cuboid": {"size": [2, 2, 2]}}}}'
```

In the .glb they are an object at `extras.locus` of the node, or of the joint for a bone. The panel edits objects only; bones take the property.

## What the engine does not do yet

It neither watches `assets/` nor reads `extras.locus`. Until then a new export shows after the engine is started again, and the components do nothing.

## Later steps

- Baked materials and physics go into `prepare` in `export.py`: it works on a copy that is thrown away.
- Dragging live: `ask` in `project.py` speaks the engine's protocol; a drag would send `set` over a connection that is kept.

## Tests

`python3 -m unittest discover blender/tests` runs Blender in the background, with settings of its own. `tests/types.json` is what a real engine answered to `types`.
