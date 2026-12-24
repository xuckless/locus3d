# locus3d in Blender

Save in Blender, and see it in the running game. For Blender 5.2 on Linux.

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

One Blender unit is a metre. Z up becomes Y up, and the front (-Y, what the Front view shows) becomes the engine's forward, -Z: move the entity with the `Model` forward, and a character walks the way it looks. The turn is on the entity above all nodes, `Scene`; the nodes below keep glTF's axes, front to +Z, so a script on a node itself goes forward along +Z. Modifiers are applied, except on meshes with shape keys. All actions go out by name; cameras do not.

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

## In the engine

Put the file on an entity: `{"Model": "models/tree.glb"}`. Its objects and bones are entities below it, by their names in Blender, with the components they were given.

- An engine that runs, also one that plays, shows every save at once. A file it can't read leaves the last good one, and the log says why.
- What a scene changes on an object stays with that object's name. Rename it in Blender, and the change is dropped with a warning; the scene's file still has it until the scene is saved.
- `"Solid": "AsSeen"` takes the object's mesh: every triangle if its `RigidBody` is `Static`, the convex hull if it moves. A flat mesh can't be the solid of a body that moves. On the entity with the `Model` it takes all objects without a `Solid` of their own.
- `locus do '{"do": "animations", "id": 7}'` lists the actions by name.

## Later steps

- Baked materials and physics go into `prepare` in `export.py`: it works on a copy that is thrown away.
- Dragging live: `ask` in `project.py` speaks the engine's protocol; a drag would send `set` over a connection that is kept.

## Tests

`python3 -m unittest discover blender/tests` runs Blender in the background, with settings of its own. `tests/types.json` is what a real engine answered to `types`. The test with a running engine takes `target/debug/locus-engine`, or the one that `LOCUS_ENGINE` names.
