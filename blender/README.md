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

One Blender unit is a metre. Z up becomes Y up, and the front (-Y, what the Front view shows) becomes the engine's forward, -Z: move the entity with the `Model` forward, and a character walks the way it looks. The turn is on the entity above all nodes, `Scene`; the nodes below keep glTF's axes, front to +Z, so a script on a node itself goes forward along +Z. Modifiers are applied as the viewport shows them, also under shape keys; one that gives the shapes different vertices, such as Weld, is left out with a warning. Meshes that are disabled in viewports and in renders stay behind.

## What comes over

| In Blender | In the engine |
|---|---|
| Objects, their parents, places and custom properties | entities by name; numbers and texts of custom properties stay in the file |
| Meshes, normals, UVs, vertex colours, modifiers | yes. Those that work on the pose, such as Corrective Smooth, only as the mesh rests |
| Lights | sun, point and spot |
| Cameras | no: the game has its own |
| Armatures | the bones with Deform ticked, and those that carry an object or components. Bones that only control stay behind |
| IK, constraints, drivers | what they do, written into every frame of every action |
| A control rig, such as Rigify's | one skeleton in one piece, each bone below the one that deforms its parent, or else below the limb that ends where it begins. The bone template, which nothing uses, is left out with a note |
| Actions | all by name, whether in use or not, each from its own first frame. A control without keys in an action stands at its rest, not where it was left in Blender. One that moves a rig and shape keys (two slots) is one animation |
| Pose markers of an action | signals of the entity that plays it, by their names, such as "footstep" |
| Shape keys | all, with their values and their animation, by actions or by drivers |
| Stretched bones | the joints are where they are in Blender. A skin next to a joint may be some millimetres off, as a bone below another can't be skewed |
| Limit Rotation constraints | in the poses they are part of, and as a `Joint` of the bone |
| Cloth modifier | as a `Cloth` of the engine, with its pin group as the mask of what it hangs by; the settings and the baked motion stay behind |
| Hair Curves | as lines with a `Hair` of the engine, each moved by the bones that move its Surface where it grows, as its modifiers leave it in the rest pose; the colour of its material and the radius at the roots come along, pictures do not. Turn older particle hair into Hair Curves first |
| Vertex group `Pin` | the same mask, for an object with a `Cloth` in the panel |
| Attributes of vertices whose names begin with `_` | yes, for shaders of your own |
| Other physics of Blender: rigid bodies, soft bodies | no: `RigidBody` and `Solid` in the panel |
| Bendy bones | as straight ones: a curved limb is a little less round at the elbow |
| More than four bones on one vertex | the strongest four |
| Principled BSDF: values, pictures, normal maps, a picture times a colour | yes |
| Noises, ramps, bumps, mixes and other nodes before it | baked to pictures, for a material that has any; the report says which |
| Tiled pictures (UDIM) | baked to one |
| Diffuse, glossy and emission shaders, one of these mixed with Transparent, glass and refraction | as the nearest Principled BSDF, with a note; glass is a nearly clear film |
| Anisotropic | no, with a note |
| Other surfaces: other mixes, toon, hair | no, with a warning |
| Volumes, displacement | no |
| Animated materials, lights and visibility, NLA mixes | no: only single actions |

An action finds what it moves by the name in its slot or, failing that, by the bones and shape keys it names.

### Baked materials

A material is baked only if a node before its Principled BSDF is one that glTF has nothing for. Then its base colour, metalness, roughness, alpha, normal and emission become pictures, those of them that a node leads to, on a map of the mesh that is made for it. Each mesh gets its own. Their size is *Baked Pictures* in the panel, 1024 at first (`scene.locus_export.bake_size`). Every export bakes anew, on the processor, which takes longer the larger they are. The other inputs of the BSDF, such as Coat, can't be pictures, and a noise on them is lost with a warning.

What MaterialX and OpenPBR would add: a baked picture is as sharp as its size, is wrong for what depends on the view, and weighs memory for every mesh. MaterialX is a file format for the nodes themselves, so noises, ramps and mixes would stay formulas that the GPU works out at any distance, with parameters that a game could change; OpenPBR is one agreed surface, much like the Principled BSDF, with coat, fuzz, subsurface and thin film meant the same in every program. Blender's Principled BSDF maps onto it nearly one to one, but not every node of Blender has one in MaterialX. For the engine it takes a translator of the graphs into its shaders and a surface with those layers, instead of Bevy's StandardMaterial. That belongs to the look of phase 4; until then materials are baked.

## Without a window

```
python3 blender/locus_blender/job.py [--blender <program>] tree.blend
```

One line of JSON on stdout, with the files, their warnings and what was baked. Exit code 0: all files are up to date; 1: something failed; 2: wrong arguments.

## Live link

*Live Link* in the panel (Properties, Scene, locus3d) shows in the running engine what is moved in Blender, while it is dragged and before it is saved. It is off until it is ticked, for this session of Blender only.

- What moves are the objects of files that were exported before: places, turns and sizes, also of lights. Cameras are not in the files. Meshes, materials and new objects come with the next save.
- The engine shows how the open scene differs from the exported files, and the next export writes just that. Without a save it goes back to its files when the link is turned off, another .blend is opened or Blender ends.
- In the engine it is no edit: nothing to undo, nothing unsaved. What a scene places itself stays where the scene has it.
- An engine that plays shows it too. A `Static` or `Kinematic` body goes along and pushes nothing on its way. A `Dynamic` body stays with the physics until the game stops, and so does whatever the game, a script or an animation has moved since Play.
- Bones, what hangs on a bone and meshes that bones move wait for the export.
- It speaks to the newest engine that runs in the project's directory, over that engine's socket in your runtime directory; there is no network. With no engine it does nothing. Blender never waits for the engine: moves during an answer go out together.

## Components

Properties, Object (or Bone), locus3d Components edits the engine's components by its own schemas. They are asked of the engine that runs in the project, and kept in `.locus/types.json`. Sizes are the engine's: Y is up.

They are one custom property, `locus`, so a script sets them as well:

```python
bpy.data.objects["Crate"]["locus"] = '{"RigidBody": "Dynamic", "Solid": {"Of": {"Cuboid": {"size": [2, 2, 2]}}}}'
```

In the .glb they are an object at `extras.locus` of the node, or of the joint for a bone.

### Physics on bones

Select a bone in Pose Mode: Properties, Bone has the same panel.

- `Solid` begins as a capsule that fits the bone, `{"At": {"shape": ..., "center": ...}}`; it is in the bone's axes, which go along Y. With `"RigidBody": "Kinematic"` it goes along with the animation and pushes things.
- `Mass` is in kilograms.
- `Joint` says how far the bone turns against the body above it, in degrees about its own axes. A Limit Rotation constraint in local space, on the bone or on a control that lies where it does, such as Rigify's `shin_fk.L`, fills it in. One set in the panel goes before that.

The engine's `Ragdoll`, on the entity with the `Model`, makes bodies of them: the capsules, the masses, hinges (two axes at 0) and cones with a twist (about Y). For Rigify's and CloudRig's human rigs it works them out by itself; what a bone says here goes before that.

## In the engine

Put the file on an entity: `{"Model": "models/tree.glb"}`. Its objects and bones are entities below it, by their names in Blender, with the components they were given.

- An engine that runs, also one that plays, shows every save at once. A file it can't read leaves the last good one, and the log says why.
- What a scene changes on an object stays with that object's name. Rename it in Blender, and the change is dropped with a warning; the scene's file still has it until the scene is saved.
- `"Solid": "AsSeen"` takes the object's mesh: every triangle if its `RigidBody` is `Static`, the convex hull if it moves. A flat mesh can't be the solid of a body that moves. On the entity with the `Model` it takes all objects without a `Solid` of their own.
- `locus do '{"do": "animations", "id": 7}'` lists the actions by name, and `{"Animation": {"name": "Walk", "speed": 1, "looped": true}}` beside the `Model` plays one, shape keys included, while the game runs. In Edit the model stands in its rest pose. Its poses are those of Blender's frames, straight in between.
- An `AnimationGraph` in its place mixes actions and goes from one to another, by a file of the project; the project's `AGENTS.md` shows one. Actions that are mixed, such as a walk and a run, should begin with the same foot.
- An action that gets on, instead of walking on the spot: `"root_motion": "Entity"` on the `Animation` moves the entity by its topmost bone. In a Rigify rig animate the control `root`, and tick Deform on that bone once the mesh is bound, or it stays behind and the hips stand in for it, sway and all.
- Actions for motion matching (`matching` in the project's `AGENTS.md`) get on too, as they were captured, by the bone `root` or by the hips alone: where the root stays in its place the engine takes the way of the hips and smooths it. In the rest pose the character looks along Blender's -Y. One that loops ends with the pose it begins with, farther on.
- `{"Jiggle": {"chains": [{"bone": "Tail1"}]}}` beside the `Model` has that bone and those below it swing by themselves. Leave them without keys, or key them for the pose they swing about.
- A cape is an object of its own, bound to the bones it hangs on, with a Cloth modifier whose pin group holds its upper edge. Make its faces about 3 cm wide: they are the grain of its folds. Model it 1 or 2 cm outside of the body.
- `{"Feet": {}}` beside the `Model` puts the feet of a Rigify or CloudRig character on uneven ground.
- Each bone's joint is where Blender has it, to a tenth of a millimetre; a test measures it.

## Later steps

- What more Blender's exporter can't express goes before it in `write` in `export.py`: it works on a copy that is thrown away.

## Tests

`python3 -m unittest discover blender/tests` runs Blender in the background, with settings of its own. `studio` in `tests/make.py` has the traits that broke the export of a real film character, Rain by Blender Studio (CC-BY, not in this repository). `tests/character.py` makes a character on a Rigify rig, and `tests/poses.py` says where Blender has its bones. `tests/types.json` is what a real engine answered to `types`. The test with a running engine takes `target/debug/locus-engine`, or the one that `LOCUS_ENGINE` names.
