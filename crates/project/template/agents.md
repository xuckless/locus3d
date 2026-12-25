# {name}

A game on the locus3d engine. Scenes hold entities, entities have components, scripts move them. You can do all of it without a window, with the `locus` command line; run it, and start engines, in this directory. (Have the `locus` MCP server? Its tools are the same commands.)

## The loop

Look, change, playtest, read the errors.

```sh
locus start scenes/main.bsn                # an engine that stays; prints its socket and the file of its log
locus do '{"do": "query", "fetch": ["Transform"]}'    # every entity: id, name, place
locus do '{"do": "look"}'                  # what the camera sees, in words
locus do '{"do": "screenshot", "path": "view.png", "from": {"eye": [6, 4, 8], "at": [0, 0, 0]}}'
locus do '{"do": "preview", "file": "scenes/coin.bsn"}'     # a small picture of a scene or model file
locus do '{"do": "spawn", "components": {"Name": "Crate", "Shape": {}, "Solid": "AsSeen", "RigidBody": "Dynamic", "Transform": {"translation": [3, 2, 0]}}}'
locus do '{"do": "set", "id": 2, "component": "Transform", "path": "translation.z", "value": -2.5}'
locus do '{"do": "undo"}'
locus do '{"do": "scripts"}'               # each script's state and last error, with line and column
locus do '{"do": "save"}'                  # to the file it came from
locus do '{"do": "quit"}'
locus run playtest.jsonl                   # its own engine; stops at the first line that fails
```

A picture shows no movement. `film` does: it runs the paused game on and has one entity with all below it, such as a character with its clothes and hair, in pictures of it alone, 15 a second, from places that stand still. What is held meanwhile goes along, so one command films a turn:

```sh
locus do '{"do": "pause"}'
locus do '{"do": "film", "id": 1, "path": "films/turn", "ticks": 90, "views": ["side", "top"],
           "with": [{"ticks": 45, "actions": {"move": [0, 1]}}, {"ticks": 45, "actions": {"move": [0, -1]}}]}'
```

In `films/turn` are then `side/0000.png` and the others, on nothing, `side/scene.png`, the place without the figure, and `film.json`, which says for each picture its tick and where every bone is in the world. `bones.json` says the same for every tick: a foot that stands must be at one place in it, or it slides. Views are `"side"` (it looks to the right), `"front"`, `"back"`, `"top"` and `"three_quarter"`, by how it stands at the beginning, or `{"eye": [6, 2, 8], "at": [0, 1, 0]}`. `"every": 2` takes 30 a second, for what is fast. With `"views": []` only the bones are written, without a GPU too. Look at some of the pictures before you say that a movement is right.

What there is to know about commands and components, ask the engine; do not guess:

```sh
locus tools                                # all commands, in a line or two each
locus tools hold                           # one of them, with the JSON schema of its arguments
locus start
locus do '{"do": "types"}'                 # all components, with JSON schema and default
locus do '{"do": "quit"}'
```

An error says what would have worked. What scripts print is in the log file that `locus start` names.

## Scenes

Change scenes by commands (`batch` takes many edits as one). A file in `scenes/` can be edited too; then `open` it again. Metres, Y up, a camera looks along -Z, rotations are quaternions [x, y, z, w]. Fields left out have their default; so does `locus::Id`, but commands and playtests name entities by it, so give one.

```bsn
bevy_ecs::hierarchy::Children [
    #Ground
    locus::Id(0)
    locus::Shape::Plane { size: glam::Vec2 { x: 20.0, y: 20.0 } }
    locus::Solid::AsSeen
    avian3d::dynamics::rigid_body::RigidBody::Static
    --
    #Player
    locus::Id(1)
    locus::Shape::Capsule { radius: 0.4, length: 1.0 }
    locus::Solid::AsSeen
    locus::Character
    locus::Script { file: "scripts/player.ts" }
    bevy_transform::components::transform::Transform { translation: glam::Vec3 { x: 0.0, y: 0.91, z: 0.0 } }
]
```

A `Shape` is seen. With `Solid` it is also touched and hit by rays; a `Solid` can have another form, `{"Of": <Shape>}`, or one off the entity's middle, `{"At": {"shape": <Shape>, "center": [0, 0.5, 0]}}`. `Mass` is in kilograms; without one, a cubic metre weighs only 1. `RigidBody` says how it moves: `Dynamic` falls and is pushed, `Kinematic` moves by its velocity alone, `Static` stays. A `Trigger` in the place of `Solid` stops nothing and only tells `touched` and `parted`, as the coin does.

A `Character` walks: up steps and slopes, along walls, on what moves. How fast, how high and how steep are its fields. Scripts and commands tell it what to do by its `Steer` (`go` is right and forward, up to 1; `heading` says where forward is, in degrees left of -Z; `jump`; `crouch`), and read from its `Stance` its velocity and the `ground` with `entity`, `point` and `normal`, null in the air. Do not move it by its `Transform`, but to put it somewhere else.

`Follow` on a camera has it follow an entity and turn about it by the action `look`. Its `Orbit` has the `yaw` that a `Steer` takes as its `heading`, and the `pitch`. While that action goes by the mouse, a click catches the pointer in the engine's own window; Escape, a pause and turning the action's context off, as for a menu, let go of it.

A `Surface` gives a `Shape` a plain colour. A `Material` gives it pictures: `{"Shape": {"Cuboid": {"size": [6, 3, 0.3]}}, "Material": {"file": "materials/brick.material.json"}}`. Write that file in `assets/`, for as many entities as you like; a change of it or its pictures shows at once:

```json
{
  "pictures": { "color": "bricks/color.png", "normal": "bricks/normal.png", "roughness": "bricks/rough.png" },
  "tile": [1.5, 1.5]
}
```

- `tile` is how many metres one picture covers on a `Shape`, so a long wall does not stretch it; `offset` and `turn` move and turn it.
- The other pictures are `metallic`, `occlusion`, `emission`, `height` (with `depth`, 0.02 say, gaps look deep) and `packed`: occlusion, roughness and metallic in red, green and blue. All are PNG or JPEG files in `assets/`.
- `base_color`, `metallic`, `roughness` and `emissive` are multiplied with their pictures, or stand alone. `bumps` makes the normal picture stronger or weaker.
- Bumps that look like dents: the normal picture was made for DirectX, so set `"directx": true`.
- `"alpha": {"CutOut": 0.5}` is for leaves and fences, `"SeeThrough"` for glass; `both_sides` shows the back.
- `{"do": "set_material", "file": "materials/brick.material.json", "path": "pictures.normal", "value": "bricks/normal.png"}` changes one field, or makes the file. The editor does the same; unlike a change of the file by hand it can be undone, and what would be wrong is refused.
- `{"do": "materials"}` lists them with what is wrong with each, and has the schema and the defaults of such a file. `preview` draws one on a sphere.

On a `Model` a `Material` takes the place of what its file says; `"named": {"Bark": "materials/bark.material.json"}` does so for the material of that name alone (`{"do": "materials", "id": 7}` has the names), and one on a node of the model for that node. There a `tile` of 1 is as the model was made.

An `Environment`, on one entity, is what is around the scene, and how the cameras take it in: `exposure` (11 for the default sun, 7 for a room; one more is half as bright), `tone`, `contrast`, `saturation`, `occlusion`, `edges` (with `"Temporal"` shadows are softer, and a light with `contact_shadows_enabled` has those too that are small, such as under a shoe), `rays` (light that bounces, for a desktop GPU with ray tracing: a sunlit wall lights the room in its colour, it is dark where no light gets to, and smooth things mirror what is around them; without such a GPU the picture is the plain one), `upscaling` (where the GPU has too much to do: `{"Plain": "Quality"}` draws two thirds of the width and height and makes the picture large again, `Balanced` 58 %, `Performance` a half, `UltraPerformance` a third; less sharp, and without `occlusion`. `Dlss` in place of `Plain` is for an engine built with it, and is `Plain` elsewhere; what a game that ships it owes NVIDIA is in the engine's `DLSS.md`), `bloom`, `shadows` (how far the sun's reach), `wind` (metres a second along X, Y and Z, for `Cloth` and `Hair`) and `sight`, how far one sees through the haze. Its `sky` also gives light: `{"Gradient": {"top": …, "horizon": …, "ground": …}}` as bright as `brightness`; `{"Picture": "sky.hdr"}`, a picture of all directions in `assets/`, HDR or EXR; or `"Atmosphere"`, where the height of the DirectionalLight makes noon, evening (set `exposure` to 9 or so) and night. A picture that is burnt out or too dark needs another `exposure`, not other lights. A scene without one has the default. A phone draws it more lightly: edges are always `"Multisampled"` or off, without bloom, occlusion and far shadows, and the default sky stands in for an `"Atmosphere"`.

An `Effect` plays an effect file where the entity is: sparks, dust, smoke, fire. It goes along the entity's own Y, for as long as it is `on`. For what is over soon, as at a hit, a script calls `burst(file, at, direction)`, or you `{"do": "burst", "file": "effects/sparks.effect.json", "at": [0, 1, 0]}`. Write the file in `assets/`, its name ending in `.effect.json`; a change shows at once:

```json
{
  "parts": [{
    "look": "Spark", "blend": "Add", "burst": 60, "life": [0.3, 0.9], "speed": [2, 8], "spread": 60, "gravity": 1, "bounce": 0.4,
    "size": [0.012, 0.004], "color": [[1, 0.9, 0.6, 1], [1, 0.4, 0.1, 1], [0.9, 0.2, 0, 0]], "glow": 14
  }]
}
```

- All `parts` play at once: a fire has flames (`"look": "Smoke"` with `"blend": "Add"`), smoke and sparks. `burst` come at once, `rate` in a second. What is left out has a default; `{"do": "effects"}` has them with the schema, what is wrong with each file, and what plays now.
- `size` and `color` go from the first to the last over the life; end with an alpha of 0. Smoke and dust: `"lit": 1`, `"drag": 2`, some `"swirl"`, a `gravity` of 0 or a little less, a size that grows.
- `"look": "Trail"` is a band behind a weapon, on an entity that lies along the blade with its Y, in its middle; `size` is the blade's length. It shows only while that moves.
- With `"when": "touched"`, or any other signal of the entity, an `Effect` plays once each time that comes, and `"struck"` plays it where the entity struck.
- Nothing in a game can depend on particles, and without a GPU there are none. `preview` draws an effect at its height; or `burst`, `step` some ticks and take a `screenshot`.

A `Sound` plays a file of `assets/` (WAV, OGG or FLAC) from where the entity is: `{"Sound": {"file": "sounds/fire.ogg", "looped": true, "volume": 0.8, "reach": 20}}`. It is as loud as `volume` within a fifteenth of its `reach` and not heard beyond it, comes from where it is for the scene's camera, and is dull behind a static wall; `"reach": 0` is for music, everywhere alike. `pitch` 2 is an octave higher, `chance` 0.1 makes each time a little different, `bus` is `Effects`, `Music` or `Voices`. With `"when": "touched"`, or any other signal, it plays each time that comes; `"struck"` plays it where the entity struck, the harder the louder. One that is over emits "ended". A script plays one once with `playSound(file, at, {volume, …})`, or you `{"do": "play_sound", "file": "sounds/hit.wav", "at": [0, 1, 0]}`; `{"do": "set_volume", "bus": "Music", "volume": 0.5}` is what a menu does. An engine without a window never plays aloud, nor one with `LOCUS_SILENT` set: read with `{"do": "sounds"}` what plays and how loud it is at the camera, or have `{"do": "record_sound", "path": "heard.wav"}` write what is heard, by the ticks, until `{"do": "record_sound"}`.

A `Terrain` is ground with hills, its middle at the entity: `heights` is a square grey picture in `assets/` (PNG of 16 bits, or .raw/.r16; white is `height` metres above black, and black `depth` metres below the entity, the upper edge is at the back), `size` its metres along X and Z. Best are 1025, 2049 or 4097 pixels to a side. Up to four `surfaces` (`{"material": "materials/grass.material.json"}`, a file as a wall has it; or `{"color": "land/grass.png", "normal": …, "roughness": …, "tile": 3}`, `tile` being the metres one picture covers) are mixed by `weights`, a picture whose red, green, blue and alpha are how much there is of the first to the fourth. `"Solid": "AsSeen"` with `"RigidBody": "Static"` makes it ground to walk on. To put something on it, ask for the height and the slope with `cast` from above. A change of its files shows at once. For a wide view give the `Environment` large `shadows`, 3000 say.

`sculpt` shapes a `Terrain` and paints it: `{"do": "sculpt", "id": 7, "brush": "raise", "along": [[0, 0, 0], [40, 0, -10]], "radius": 12, "strength": 5}` makes a ridge 5 metres high along that line. The other brushes are `"lower"`, `"smooth"`, `{"flatten": {"height": 12}}` and `{"paint": {"surface": 1}}`; for these three `strength` goes up to 1. The ground stays between `depth` below the `Terrain` and `height - depth` above it. A flat `Terrain` without pictures gets them this way, and a `depth` of a quarter of its `height` if it has none, so that it can be dug into. Each call is one step to `undo`, and `save` writes the pictures.

A `Scatter` beside a `Model`, on an entity right below the `Terrain`, puts many copies of the model on it: `{"Model": "models/pine.glb", "Scatter": {"density": 40, "slope": [0, 25], "height": [5, 120], "seed": 3}}`, with `density` for each 100 by 100 metres. They are the same in every run and go with the ground when it is sculpted. They are no entities of their own; with `Solid` each is solid. Give those that nobody needs to see from afar a `sight`. With `"surface": 1` they stand only where that surface of the `Terrain` is painted.

A `Navmesh` is where walkers can go: `{"Navmesh": {"size": [60, 20, 60], "radius": 0.4, "height": 1.8}}` on an entity in the middle of that box. It is made in the background from all that is `Solid` and `Static`, terrain too, and anew where that changes, also in the game; `step_height` and `steepest_slope` are best as in the `Character` that walks there. Walkers of another size need another one. A `NavArea`, a box with a `size`, makes its ground dearer by `cost`, or none at all if `closed`. A `NavLink` leads from its entity `to` a place seen from there which no ground joins to it: over a gap, off a ledge, through a door; without `open` nobody takes it. `by` says how one gets over it: `Walk`, `Jump` or `Door`, where one waits until nothing solid is in the way; the link's entity then emits "knocked", with the id of who waits, for a script to open it. Keep the ground out of a doorway with a `NavArea` that is `closed`. `{"do": "path", "from": [-6, 0, -4], "to": [6, 0, 4]}` says the way one would take, and `{"do": "navmeshes"}` how much ground there is and which links don't reach it.

A `Navigator` makes a `Character` walk by itself, on the `Navmesh` that fits its size and around others: `{"Navigator": {"goal": {"Place": [6, 0, 4]}, "speed": 0.5}, "Solid": {"Of": {"Capsule": {"radius": 0.4, "length": 1}}}}`. The `goal` is `"None"`, a `Place` on the ground, or an `{"Entity": 7}` that it follows until it is within `distance`. It writes the `Steer`, which is yours again without a goal. It goes round one that stands. Where it can't get by, or the other stands on its goal, it waits, and goes on when that one leaves. Its `Route` tells how it gets on: `state`, the `next` place, the `metres` left, and in `blocked` the id of who it waits for. Its signals: "arrived", "lost" when no way leads there and it stands as near as one gets, "blocked" when something holds it up, or as it begins to wait. One in a `Cell` stands still while that is away; when it comes back it looks for its way anew, without a second "arrived" or "lost". To a place whose cell is away no way leads, until that comes: it is lost and then goes on by itself.

A world too large to be there at once stands below an entity with `Cells`: `{"Cells": {"size": 64, "reach": 200}}`. Spawn things with it as their `parent`, with their place from there; the engine puts each into the square `Cell` where it is, an entity between the two, from whose middle its `Transform` counts then. Each cell has a file beside the scene's, `main.cells/7/3_-2.bsn` for the cell 3, -2 of entity 7, and only those within `reach` of the camera, or in the game of a `Character` that is in no cell, are loaded. The others are seen as one simple mesh each, so that the land does not end there; only the eye knows of those, and what has bones is not on them. `cells` lists all; `query` finds only what is there. `get`, `set`, signals, references and undo reach every entity by its id. To see what is far, `look`, `cast` or `screenshot` from there. A place far from the middle is exact in a cell, 100 km away too; for one that is in no cell 32 bits are good to 8 mm there. The `Transform` of a thing in a cell counts from the cell: a script asks `place(entity)` for where it is in the world. `{"do": "split_terrain", "id": 4, "across": 8}` cuts a `Terrain` that is too large to be there at once into tiles in such cells, which look, are walked on and are sculpted as one. Keep out of cells what always counts: the player, the camera, the sun, the `Environment`. In a game a cell that is left keeps the components of what is in it until the game ends, and its scripts keep their variables.

`Senses` notice those that have a `Presence`: `{"Senses": {"sight": 20, "cone": 110, "sides": ["player"]}}` on a guard and `{"Presence": {"side": "player"}}` on the player. It sees along its -Z, but not through what is `Solid`, feels who touches it, and hears the `Sound` of one with a `Presence` or of what hangs below it, within the sound's `reach` times its `volume`, behind a wall from less than half as far; `hearing` 0.5 is half as good, 0 deaf. What only a script or `play_sound` plays, such as a step, is heard if it says who makes it: `playSound("sounds/step.wav", at, {by: self, reach: 12})`. By hearing alone it knows the place, but stays at `Suspected` or `Remembered`. To lure a guard, throw a stone with a `Presence` whose `side` it listens for. What it knows is in its `Noticed`, the most certain first: of each `entity` the `state` (`Suspected`, `Present`, `Remembered`), the `certainty`, the `place` where it was last and the `age` of that. Its signals, with the other's id: "heard" (after a second without news of it), "noticed", "unseen", "forgotten". Lower `visible` for one that hides. While its cell is away no time goes by for one with `Senses`: it comes back with what it knew. One whose own cell goes away is as one out of sight: remembered where it was, forgotten in time, and the same `entity` when it is back.

A `Behaviour` has somebody act by itself, by a tree in a file: see "Behaviour" below.

An `Instance` shows another scene file below its entity: `{"Instance": "scenes/coin.bsn"}`. A change of that file shows wherever it stands. `query` gives the ids of what is in it; changes you make there are kept in the scene around it. `get` says in `changed` which components differ from the file, and `revert` takes them back to it.

A `Model` does the same with a glTF file in `assets/`: `{"Model": "models/tree.glb"}`. Each save from Blender shows at once, also while the game runs. A mesh is `Solid` with `AsSeen`, and `animations` lists what the model can play; `{"do": "pose", "id": 7, "animation": "Walk", "seconds": 0.4}` shows it at that moment, for a `screenshot`, while you edit, and changes nothing. Bones and objects of the model move as entities: scripts read their `Transform`, and a `Solid` on one goes along. The engine has each model cooked in the background, in `.locus/`, so that it loads faster, has fewer triangles the farther away it is, and takes less memory; nothing but that depends on it. `locus cook` does it for all models at once.

## Animation

An `Animation` beside the `Model` plays an action while the game runs: `{"Animation": {"name": "Walk"}}`, with `speed` and `looped` if they are not 1 and true. A script can set another name, which comes in over `fade` seconds.

For a character, use an `AnimationGraph` in its place, `{"AnimationGraph": {"file": "animations/player.json"}}`, and write that file:

```json
{
  "parameters": {"speed": 0, "strike": 0},
  "once": ["strike"],
  "layers": [
    {
      "name": "body",
      "states": [
        {"name": "Move", "along": ["speed"], "actions": [
          {"action": "Idle", "at": [0]}, {"action": "Walk", "at": [1.5]}, {"action": "Run", "at": [4]}
        ]},
        {"name": "Sprint", "actions": [{"action": "Run"}], "speed": 1.5}
      ],
      "transitions": [
        {"from": "Move", "to": "Sprint", "when": {"speed": {"above": 5}}, "fade": 0.3, "in_step": true},
        {"from": "Sprint", "to": "Move", "when": {"speed": {"below": 4.5}}, "fade": 0.3, "in_step": true}
      ]
    },
    {
      "name": "arms",
      "bones": ["Chest"],
      "states": [{"name": "Free"}, {"name": "Strike", "actions": [{"action": "Strike"}], "looped": false}],
      "transitions": [
        {"to": "Strike", "when": {"strike": {"above": 0}}, "fade": 0.1},
        {"from": "Strike", "to": "Free", "after": 0.8, "fade": 0.2}
      ]
    }
  ]
}
```

- `parameters` are numbers with their first values. Scripts set them with `animate`, as does the command `{"do": "animate", "id": 7, "parameters": {"speed": 2}}`. One in `once` goes back after a tick.
- A state plays one action, or mixes several by where the one or two parameters in `along` are between them. Mixed actions are stretched to one length: begin each with the same foot.
- The first transition that fits is taken; without `from` it leads there from every other state. `when` takes `above` and `below`; all of it has to be so. `after` waits until that part of an action that is not `looped` is over. `in_step` goes on at the same part of the way.
- A layer covers those before it, on its `bones` and all below them. A state without actions lets them through.
- What is wrong with it, and where: `{"do": "graphs"}`. A graph that is broken goes on as it was before.
- Where it is: `AnimationState`, whose `layers[0].playing[0].state` is the state of the first layer.

An action that walks away from its place has root motion: with `"root_motion": "Entity"`, on an `Animation` or a state of the first layer, the entity goes that way instead of the mesh, and with `"Told"` only `velocity` and `turn` in `AnimationState` say it, for a script to use. The root is the topmost bone that the action moves.

Moments of an action that have names, pose markers in Blender, are signals of the entity: a marker "footstep" calls what its `Connections` say for "footstep", with `{"action": "Walk"}` as data. Of mixed actions the strongest tells its own.

`{"Feet": {}}` beside the `Model` puts its feet on uneven ground: each on the `Solid` below it, up to `reach` metres above or below the entity, turned to the slope, the hips lowered as far as they have to. A foot that the animation has standing is held where it stands. The entity's place is the level ground of the animations. It finds the bones of Rigify and CloudRig characters; name the `legs` of any other.

### A character that walks

`{"Jiggle": {"chains": [{"bone": "DEF-Ponytail1"}]}}` beside the `Model` has a ponytail, a tail, ears or the ends of a scarf swing by themselves: that bone and all below it. `swings` is how stiff it is, in swings a second: 0 a rope, 1.5 hair, 5 nearly stiff; `damping` how soon it is still, `bend` how far each bone may turn, in degrees, and `radius` how far it keeps from the body and the ground. The body is found as for a `Ragdoll`. An error names the bones that the model has. Farther than 40 metres from every camera of the scene it goes with the animation alone. In the editor choose the Pose tool, click a joint, and turn on "Bone Swings by Itself".

`Cloth` has a cape, a skirt or a flag hang, fall and blow. In Blender, give the object a Cloth modifier with a pin group, or a vertex group named `Pin`: at 1 a vertex is held where the animation has it, at 0 it is free, in between it goes no farther than `loose` allows. The object's node then has a `Cloth`; change it as any other component. Bind the cloth to the bones it hangs on. For a flag, `{"Shape": {"Plane": {"size": [1, 1.5]}}, "Cloth": {"held": "Edge"}, "Transform": {"translation": [0.75, 3, 0], "rotation": [0.5, 0.5, 0.5, 0.5]}}` hangs by its -Z side, which that rotation turns to -X; `"Corners"` holds only the two ends of it. `weight` is in kilograms a square metre, `stiff` goes from 0, silk, to 1, leather; `folds` keeps it out of itself; `tears` at 1.5 has it tear where it is half as long again as it was made, and 0 never. `wind` in the `Environment`, such as `[4, 0, 1]` in metres a second, blows on all of them. While the game runs it is cloth; in Edit it stands as it was made. Cloth keeps off the figure's body, solid boxes, balls, capsules and the ground, but not out of the walls of a model that is solid as it is seen. It is only for the eye, and is worked out on the GPU: scripts can't ask where it is, a `--no-gpu` engine moves it with its bones, farther than 40 metres away it is not cloth, `rays` go past it, so no mirror has it.

`Hair` shows strands. In Blender, let a Hair Curves object grow on the head (its Surface); its node then has a `Hair`, and the strands go with the head's bones, each swinging about the style it was combed to. A strand has 12 points in the game however many it had, and 60000 strands are the most; 10000 with a `width` of 0.0007 metres cover a head. `stiff` goes from 0, a rope, to 1, sprayed; `loose` is how far, in metres, an end may be from its style; `shine` goes from 0 to 1. The colour is that of its material, without pictures. `wind` blows on it, and it keeps off the body and off solid things as `Cloth` does. Farther than 15 metres away, and on a phone, it is fewer and wider ribbons that go with the bones alone; what else is said of cloth holds for it too.

Cloth, hair and jiggling bones go with a `Ragdoll` too. Where all around one is still for ten seconds, it rests until something moves. An entity that is put somewhere else in one tick, more than a metre away, takes them along as they hang. A saved game does not hold how they hung: they begin anew from the pose, and the same for each load.

The controller is on one entity, `{"Character": {}, "Solid": {"Of": {"Capsule": {"radius": 0.4, "length": 1.0}}}}`, and the model on a child of it, `{"Model": "models/hero.glb", "AnimationGraph": {"file": "animations/hero.json"}, "Feet": {}, "Transform": {"translation": [0, -0.91, 0]}}`: as far below as the middle of the capsule is above the ground. Scripts steer the parent as if there were no model.

`character` in the graph's file has the engine set parameters in every tick by what the character really does: `Speed` along the ground and `Rise` in metres a second, `Airborne` and `Crouching` 1 or 0. No script is needed for this:

```json
{
  "parameters": {"speed": 0, "air": 0},
  "character": {"speed": "Speed", "air": "Airborne"},
  "layers": [{
    "states": [
      {"name": "Move", "along": ["speed"], "actions": [{"action": "Idle", "at": [0]}, {"action": "Walk", "at": [1.5]}, {"action": "Run", "at": [4]}]},
      {"name": "Air", "actions": [{"action": "Fall"}]},
      {"name": "Land", "actions": [{"action": "Land"}], "looped": false}
    ],
    "transitions": [
      {"to": "Air", "when": {"air": {"above": 0}}},
      {"from": "Air", "to": "Land", "when": {"air": {"below": 1}}, "fade": 0.1},
      {"from": "Land", "to": "Move", "after": 0.7}
    ]
  }]
}
```

With captured actions a state can have `matching` in place of `actions`: motion matching. A few times a second the engine looks through every moment of these actions for the one that goes on best from this pose to where the character is about to go, by its `Steer`, and goes on from there. It starts, stops, turns and changes its speed without a transition for it:

```json
{
  "parameters": {"air": 0},
  "character": {"air": "Airborne"},
  "layers": [{
    "states": [
      {"name": "Move", "matching": {
        "actions": ["Idle", "Walk", "Jog", "Start", "Stop", "TurnLeft"],
        "loops": ["Idle", "Walk", "Jog"],
        "mirrored": true,
        "feet": ["DEF-foot.L", "DEF-foot.R"],
        "hip": "DEF-spine"
      }},
      {"name": "Air", "actions": [{"action": "Fall"}]}
    ],
    "transitions": [
      {"to": "Air", "when": {"air": {"above": 0}}},
      {"from": "Air", "to": "Move", "when": {"air": {"below": 1}}}
    ]
  }]
}
```

- Its actions walk away from their place, as they were captured: long ones in which much happens are best. Name those that end as they begin in `loops`. Give it standing, every speed that the character has, starts, stops and turns; what is not there it can't do. With `mirrored` a turn to the left is also one to the right, by the names of the bones (.L and .R, Left and Right). `feet` and `hip` are those of Rigify if they are not given.
- `goes` says who moves the character. `"Held"`, if nothing is said: its `Steer`, softly, while the mesh goes the way of the actions, at most `leash` (0.15) metres and `leash_angle` (45) degrees from it. `"Steered"`: the same, with the mesh right on it, for a game that has to be exact. `"Animated"`: the actions, as root motion does, which looks best and obeys least: it slows down or turns only as one of its actions does. Walls and steps count in all of them. `acceleration` of the `Character` does not: `velocity_halflife` and `turn_halflife` (0.27) are the seconds until half of a new speed or turn is there.
- It never goes much faster than the fastest action, whatever `speed` says: an action plays up to `stretch` (0.15) faster or slower to keep up. Set the character's `speed` to that of your fastest action. With `"turn_speed": 0` it goes sideways and backwards and looks where a script turns it, if there are actions for that.
- Put `Feet` beside it: a foot that an action has on the ground is held there until it lifts.
- What it does: `layers[0].playing[0].matched` in `AnimationState`. `now` is the action, whether it is mirrored, and at how many seconds; `jumps` how often it went elsewhere, `down` which feet stand. Many jumps while nothing changes, or a wrong action, mean that a better one is missing, or other `weights`: `foot_places` (0.75), `foot_speeds` (1) and `hip_speed` (1) for how well the pose goes on, `places` (1) and `facings` (1.5) for how well it gets where it is to go. `search_every` (10) are the ticks between two searches, `blend` (0.1) the seconds until half of a jump is gone.

Give `at` the speed that each action was made for, or the feet slide. An action with `"root_motion": "Entity"` walks the character while it stands on the ground, before what `go` says; walls and steps count as ever. A script does the same with `drive` in the `Steer`: `{"velocity": [0, 0, -3], "turn": 0}`, for one tick, along the axes of the world.

### Being hit, falling and getting up

`{"Ragdoll": {"mass": 60}}` beside the `Model` lets it be hit. It works at once on Rigify and CloudRig characters; of any other, give the bones `Solid`, `Mass` and `Joint`. All is in the component, which commands and scripts set:

- `hit` pushes one bone, once: `{"bone": "DEF-upper_arm.L", "impulse": [40, 0, 0], "at": null}`, in newton seconds along the axes of the world. `at` is a place in the world; with it `bone` may be empty. A shove has 40, and 100 from behind has it fall.
- `state` is what it does. `Animated` is as if it had none. A hit makes it `Driven`: it follows the animation by its muscles and gives way, and after a second it is `Animated` again. When its hips are pushed farther than `balance` it is `Limp` and falls. It lies until something sets `GettingUp`, and then it stands up where it lies. Set `Limp` for one that dies.
- Its signals: "recovered", "fell", "rested" when it lies still, "stood". Connect "rested" to a function that sets `GettingUp`.

A `Character` above it does not walk while it lies, goes along with it, and walks again from where it stands. While it gets up its `Steer` is cleared.

## Staging

Poses, pieces and cameras, by commands while the scene is being edited. Each is one undo step.

- Poses. `{"do": "reach", "id": 21, "to": [0.4, 1.3, -0.5]}` bends an arm so that the hand, entity 21, comes to that place in the world, and answers with how far it is from there still; a foot in the same way. Every other bone turns by its `Transform`. Find bones by `{"do": "query", "with": ["Name"]}`. `{"do": "use_pose", "id": 7, "from": {"animation": {"name": "Walk", "seconds": 0.3}}}` has a model stand as in a moment of an animation, a good beginning; `{"file": "poses/wave.pose.json"}` as in a file that `save_pose` wrote; `"rest"` as in its own file. With the id of a bone only what is from there down, with `"mirrored": true` the sides are changed, with `"amount": 0.5` it goes half of the way. An animation that plays in the game goes over a pose.
- Pieces of a kit. A `Socket` (`{"Socket": {"kind": "wall"}}`) on an entity below the piece says where another may stand: its Z axis points out, its Y axis up. In Blender it is an empty whose front (-Y) points out. `{"do": "join", "id": 12, "to": 9}` puts piece 12 to piece 9 where two free sockets of a kind are nearest; name the sockets themselves to choose. `{"do": "put_down", "ids": [12]}` has a thing stand on what is below it. `{"do": "pack", "ids": [9, 12], "file": "scenes/house.bsn"}` makes a scene file of them, with an `Instance` in their place.
- Cameras. `{"do": "frame", "id": 3, "on": [7], "shot": "medium", "around": 30}` puts camera 3 where it has entity 7 in its picture: `wide`, `full`, `medium` or `close_up`, from 30 degrees to its right; `"over": 8` looks past the shoulder of 8. The answer says what stands between. `{"do": "look", "camera": 3}` and `screenshot` with `camera` see through it.
- `Shots` on any entity shows the game through one camera after the other: `{"Shots": {"playing": true, "list": [{"camera": 3, "seconds": 2}, {"camera": 4, "seconds": 1.5}]}}`. It emits "cut" with the number of the shot and "ended"; a script begins it with `playing`. What the actors do in each shot can hang on "cut". With `"glide": 1.5` in a shot the view comes over from the camera before it in that many of its seconds, and does not cut.
- `Timeline` on any entity changes fields of entities by keys: doors, lifts, lights, cameras, or which animation plays. `{"do": "key", "id": 30, "entity": 9, "seconds": 2, "component": "Transform", "path": "translation", "value": [0, 4, 0]}` makes a key; without `component` and `path` for where entity 9 is, without `value` as it is. `{"do": "seek", "id": 30, "seconds": 1.2}` shows the scene at that time, for `look` and `screenshot`, and without `seconds` as it is again. In a game `playing` begins it; it emits its `marks` by their names, and "ended". A `Kinematic` body goes by its velocity and carries who stands on it.

## Behaviour

`{"Behaviour": {"file": "behaviours/guard.behaviour.json", "marks": {"round": [12, 13]}}, "Navigator": {}, "Senses": {"sides": ["player"]}}` on a `Character` has it act by itself while the game runs. Write the file:

```json
{
  "values": {"health": 100},
  "do": {"first": [
    {"name": "flee", "when": [{"value": "health", "below": 30}], "go": "home", "speed": 1},
    {"name": "fight", "when": [{"noticed": "player", "state": "Present"}], "all": [
      {"go": "noticed", "speed": 1, "near": 1.5},
      {"call": "strike"}, {"wait": 0.5}
    ]},
    {"name": "search", "when": [{"noticed": "player", "state": "Remembered"}], "all": [
      {"go": "noticed", "speed": 0.6},
      {"wait": [1, 3]}
    ]},
    {"name": "listen", "when": [{"noticed": "player", "state": "Suspected"}], "all": [
      {"wait": 0.5},
      {"go": "noticed", "speed": 0.4}
    ]},
    {"name": "patrol", "all": [{"go": {"mark": "round"}, "speed": 0.4}, {"wait": 2}]}
  ]}
}
```

- The tree is asked from the top ten times a second. Each thing to do is done, failed, or still at it. What is no longer asked has stopped, so what stands first takes over as soon as its `when` holds.
- Each has exactly one of these. `first`: the first that does not fail. `all`: one after the other, until one fails. `best`: that which is worth most by its `score`. `any`: one by chance. `go`: `"noticed"`, `"home"` (where it began), `{"mark": "round"}`, the next of the entities of that name in its `marks`, or `{"wander": 8}`, somewhere within 8 metres of its home. `wait`: seconds, or two numbers that they are between. `call`: a function of its script. `emit`: a signal, with the id of whom it noticed. `animate`: parameters of its `AnimationGraph` or that of its model. `set`: its values.
  `ask`: what the language model is asked that speaks for it, which then says something; with `choose`, a list of things to do with names, it does the one that the model picks. See "Speaking" below.
- And any of these: `name`; `when`, all of which has to hold, all the time; `limit`, seconds after which it fails; `rest`, seconds before it can begin again. Until then it fails, and so does an `all` it is in; to pause between two strokes, `wait`.
- A condition has one of `noticed` (a side, `""` for any; with `state` and `within`, metres), `value` (with `above` and `below`), `call` and `chance`, and `"not": true` turns it around.
- A `score` is a list, multiplied: each has one of `value`, `noticed` (how certain it is), `distance` (to somebody of that side) and `call`, made 0 to 1 between `from` and `to`, which may be the lesser: `[{"distance": "player", "from": 20, "to": 2}, {"value": "anger", "to": 100}]`. What it is at counts a tenth more.
- A function gets its own id and `{first, seconds, noticed, with}`: whether it begins now, how long it is at it, the id of whom it noticed, and what the file says in `with`. To `call` as a thing to do it answers true or nothing for done, false for failed, `"running"` to be asked again; as a condition true or false; in a `score` a number.
- Scripts change its values with `set(id, "Behaviour", { values: { ...get(id, "Behaviour")!.values, health: 20 } })`.
- What it thinks: `Thoughts` of the entity (`{"do": "get", "id": 7}`), with all that was asked, each with its `answer` and `why`. What is wrong with a file or missing on an entity, and where: `{"do": "behaviours"}`. A change of the file shows at once; one that is broken goes on as it was.

## Speaking

A `Persona` has a language model speak and choose for its entity: `{"Persona": {"about": "Ada, a tired guard of the north gate. She knows where the key is, and does not say it to strangers."}}`. The project's `mind.json` names the model; without the file there is none, and all must work without: a question then ends in "speechless" at once, and in a behaviour the next thing is done.

- `{"do": "ask", "id": 7, "question": {"text": "Where is the key?", "by": "player"}}`, or `ask` in a script. The answer is spoken word by word as the last of the `lines` in its `Dialogue`, whose `state` is `Thinking`, `Speaking`, `Silent` or `Speechless`. Nothing waits for it. Its signals: "answered" with the text, "speechless" with why.
- With `"choices": ["flee", "fight"]` it answers with one of them, in `choice` and with the signal "chose". Without `by` the text is an instruction and no line. `"sees": true` gives it a picture of what is before its eyes. `words` is about how many it may say.
- In a behaviour, `{"ask": "What do you do?", "limit": 5, "choose": [{"name": "greet", "ask": "Greet the player."}, {"name": "hide", "go": "home"}]}` inside a `first`, with what it does otherwise after it.
- `mind.json` for work and tests without a model: `{"stand_in": "answers.json"}`, and that file: `{"answers": [{"to": "key", "say": "What key?"}, {"to": "", "say": "Move along."}]}`; the first whose `to` is in the text is taken. For a model of your own, a GGUF file run by llama.cpp: `{"llama": {"model": "/path/model.gguf", "vision": "/path/mmproj.gguf"}}`. The program is not the project's to name: the person who runs the engine names `llama-server` in the variable `LOCUS_LLAMA_SERVER`, by its whole path, outside of any project. Nothing is ever fetched. Trust a model file from a stranger as little as any other file.
- A model answers when it can, so a playtest needs a recording: `{"do": "use_answers", "from": {"record": "talk.answers.jsonl"}}` before `pause`, and before each step that is to hear an answer `{"do": "questions", "wait": true}`. With `{"recorded": "talk.answers.jsonl"}` the same playtest then repeats to the tick, without the model. After a change of what is asked, record it anew.

## Models from words or pictures

`{"do": "make_model", "file": "models/crate.glb", "text": "An old wooden crate"}` has one made, also from a picture: `"image": "assets/sketches/crate.png"`, a path in the project. It is done in the background, one after the other, and may take minutes. `{"do": "models_made", "wait": true}` answers when none is under way any more, or after a minute: ask again while one is `waiting` or `working`. When it is `done`, use it as any other: `{"Model": "models/crate.glb"}`. It has been through the cooker by then, so it can be loaded; `look` at it and take a `screenshot`, as it may be of another size than you want, or look to another side. `stop_making` ends one, or forgets one that `failed`.

- `models/crate.licence.txt`, beside it, says from what and by whom it was made, and its licence where the maker gives one. If it says "Not known", tell the person before the game goes to others.
- What makes them is a program on this machine, which the person names in the variable `LOCUS_GENERATOR` by its whole path, outside of any project. There is none at first, and none is fetched; `models_made` says so in `error`. It gets one line of JSON on its input, `{"text": "…", "image": null, "model": "/…/model.glb", "licence": "/…/licence.txt"}`, writes the .glb with its textures in it to `model` and, if it knows it, the licence as text to `licence`, and ends with 0. A shell script around such a program starts it by `exec`, so that it ends with the engine. What it prints is in `.locus/generator.log`.
- `generator.json` for work and tests without one: `{"stand_in": "made.json"}`, and that file: `{"models": [{"to": "crate", "model": "assets/models/box.glb", "licence": "MIT-0"}]}`; the first whose `to` is in the text is taken.

## Scripts

{guide}

## Input

`input.json` has the player's actions by name, with their keys, mouse, gamepad and touch inputs. Scripts and playtests use the names. `locus do '{"do": "actions"}'` shows them and their values; run `locus types` after a change. For phones an action also has `"TouchStickX"` and `"TouchStickY"`, a stick wherever a finger goes down on the left half of the screen, `"TouchTurnX"` and `"TouchTurnY"`, a finger that moves on the right half, and `"TouchTap"`, a short touch there.

## Interface

What the player sees over the game is entities too, so scenes hold them, scripts change them and `undo` knows them. A `Panel` is a box. One below no other lies on the screen, whose shorter side is always 1080 of its pixels, by `at` ("TopLeft", "Middle", …) and `offset`; those below it lie in it by `arrange` ("Column", "Row", {"Grid": 3}, or "Over" each other), `gap` and `padding`, in the order of `order` and then as they were made. The others need no `Panel` of their own beside them unless you want to change it:

- `Label`: words. `{coins}` in its `text` is what `with` says of `coins`: a `Number`, a `Text`, or a field of a component as it is now, `{"Of": {"entity": 1, "component": "Thoughts", "path": "values.health"}}`, so no script has to keep it up to date.
- `Bar`: fills its box by a value, as for health.
- `Button` emits "pressed", with `on` it is a switch; `Slider` emits "changed". `Connections` call a function of a script by them.
- `Menu`: while it is seen, all input goes to it: arrows, Tab, the stick and the pad of a gamepad move the focus, Enter, Space and the lower button press, and Escape and the right button emit "cancelled". With `stops` the game stands still behind it. Show and hide it by its `Visibility`.
- `Pin`: the box is over the entity it is below, as a name over a head.

```sh
locus start
locus do '{"do": "new_scene"}'
locus do '{"do": "spawn", "components": {"Name": "Health", "Bar": {"value": {"Number": 70}}, "Panel": {"offset": [40, 40], "width": {"Pixels": 400}, "height": {"Pixels": 24}}}}'
locus do '{"do": "spawn", "components": {"Name": "Pause", "Menu": {"stops": true}, "Panel": {"at": "Middle", "gap": 16}}}'    # answers with its id, 6
locus do '{"do": "spawn", "parent": 6, "components": {"Name": "Resume", "Button": {}, "Label": {"key": "resume", "text": "Resume"}}}'
locus do '{"do": "pause"}'
locus do '{"do": "interface"}'             # each box that is seen: its place, words and state; the menu, the focus, the language
locus do '{"do": "press", "id": 7}'        # as the player would, and only if one could
locus do '{"do": "stop"}'
locus do '{"do": "quit"}'
```

While editing, a box is seen when it or a part of it is selected. A `screenshot` through the game's own camera has the interface in it, one `from` elsewhere has not.

Words in several languages are files of [Fluent](https://projectfluent.org) messages, `locales/en.ftl`, `locales/de.ftl`: `coins = { $coins -> [one] One coin *[other] { $coins } coins }`. A `Label` with the `key` "coins" says that, with what its `with` has. What a language lacks is said in English, else by the `text`; `interface` lists it under `missing`. The player's language is that of the system, or what `use_language` chose: a setting of the player, kept beside the game and in no saved game.

What a saved game has of the interface is what stands in components: which menu is open, switches, sliders. The focus and how far a box is scrolled are not kept. A replay has what was pressed, not where the pointer was, so it holds in a window of another size.

## Signals

An entity's `Connections` say which function is called when it emits a signal, on the script of which entity. `scenes/coin.bsn` has one: `{"signal": "touched", "target": 0, "function": "take"}`. The engine emits `touched` and `parted` (data: the other body's id), `struck` when a body, or a bone of its `Ragdoll`, comes against something faster than 1 metre a second (data: `entity` it struck, `bone`, `place`, `normal`, `speed`, `impulse`; one for each bone in 10 ticks), and `removed` (data: the components it had); scripts and the `emit` command emit any other. Calls come at the end of the tick, in order. In a scene file, `target` is an id of that file. Check them, also before playing, with:

```sh
locus start scenes/main.bsn
locus do '{"do": "connections"}'           # each with what is wrong with it
locus do '{"do": "quit"}'
```

## Playtests

One command a line, or a command with what its answer must contain. `pause` starts the game held, `hold` is the player's input from the next tick on, `step` runs ticks. The same file gives the same result every time.

```jsonl
{"do": "open", "path": "scenes/main.bsn"}
{"do": "pause"}
{"do": "hold", "actions": {"move": [1, 0]}}
{"do": "step", "ticks": 30}
{"command": {"do": "get", "id": 1}, "expect": {"value": {"components": {"Transform": {"translation": [2.2, 0.91, 4]}}}}, "within": 0.1}
{"command": {"do": "query", "with": ["Connections"]}, "expect": {"value": []}}
{"command": {"do": "scripts"}, "expect": {"value": [{"state": "running", "error": null}, {"state": "running", "error": null}]}}
{"do": "stop"}
```

In `expect`, objects may leave keys out, lists must be complete, numbers may differ by `within`. End each playtest with `scripts`: a script that failed stands still and nothing else says so.

## Saved games and replays

`save_game` keeps the running game under a name and `load_game` goes on from it: `{"do": "save_game", "name": "slot 1", "about": {"level": 2}}`. Scripts do the same after the tick that asks for it. What is kept is how the game differs from its scene: components, what was spawned and removed, cells that are away, the speed of bodies. So put what is to last into components. For what a script holds in variables it exports `saving`, which gives it for one entity, and `loading`, which gets it back before the first tick after a load; one whose cell is away is not asked. When you change the scene later, old saved games show the change, but for what the game had changed itself. The paths of walkers and the steps of behaviours begin anew, and a `Persona` that had not answered yet is asked again. Sounds go on from where they were; particles do not.

`record` starts the game held and writes down what goes into it, also what a person does after `play`; `stop` ends that. `replay` plays it again and says whether every entity ends as it did; what a model answered is in the file, so none is needed. Keep one for a bug, or of a whole level, and see after a change what it broke. The scene has to be saved.

```sh
locus start scenes/main.bsn
locus do '{"do": "record", "path": "jump.replay.jsonl"}'
locus do '{"do": "hold", "actions": {"jump": 1}}'
locus do '{"do": "step", "ticks": 60}'
locus do '{"do": "stop"}'
locus do '{"do": "replay", "path": "jump.replay.jsonl"}'   # {"ticks": 60, "same": true, "differs": []}
locus do '{"do": "quit"}'
```

## A finished game

`locus package` makes one for somebody who has nothing of the engine: in `.locus/packages`, or where `--out` says, a directory with a program and its files for `--target linux` or `windows`, and an APK for `android` (`android-x86_64` for an emulator). Everything is cooked and compiled beforehand; Markdown, playtests, `saves` and what begins with a dot are left out, and so is every picture that is only in cooked ones. Fonts, sounds and pictures of others bring licences of their own: put those texts beside them, and they go along. With `--trial` it takes commands as an engine does, so that you can look into it; never give that one away. The APK is signed with a key that proves nothing, unless `--key` names a keystore; `apksigner` asks for its password itself.

`game.json` beside this file says the rest, and may leave anything out: `{"name": "Coin Run", "id": "com.example.coinrun", "scene": "scenes/main.bsn", "version": 1}`. Android knows a game by its `id` for ever, and takes a new APK only with a `version` at least as high and the same key. Saved games are in the player's own directory, in Linux `~/.local/share/<name>`.

It needs a program that plays games there (`LOCUS_PLAYERS` names their directory, else `players` beside `locus`). `tools/player.sh` in the engine's repository builds one for each system. TypeScript does not run on Android yet; Rust scripts do.

## Mistakes agents make

- Editing while the game plays or is paused: `stop` takes it all back. Stop first, then edit and save.
- `insert` for one field: it replaces the component, and what you leave out becomes the default. Use `set`.
- An action held twice: `pressed` is true in one tick only. Between two presses, `hold` without it and `step` at least one tick.
- Allowing a project by yourself: where `status` says `"trusted": false`, it was not made on this machine and none of its scripts runs. They could run any program, so the person at the machine decides: in the editor, or by `locus trust` here. Ask them.
- A second engine: `locus do` finds the engine if one runs; else name it with `--engine <socket>`. `quit` the ones you start.
- An engine started in another directory: it finds no scripts, as their paths are from where it starts.
- Trusting a script because it was saved: ask `scripts`.
