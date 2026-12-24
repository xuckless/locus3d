# {name}

A game on the locus3d engine. Scenes hold entities, entities have components, scripts move them. You can do all of it without a window, with the `locus` command line; run it, and start engines, in this directory. (Have the `locus` MCP server? Its tools are the same commands.)

## The loop

Look, change, playtest, read the errors.

```sh
locus start scenes/main.bsn                # an engine that stays; prints its socket and the file of its log
locus do '{"do": "query", "fetch": ["Transform"]}'    # every entity: id, name, place
locus do '{"do": "look"}'                  # what the camera sees, in words
locus do '{"do": "screenshot", "path": "view.png", "from": {"eye": [6, 4, 8], "at": [0, 0, 0]}}'
locus do '{"do": "spawn", "components": {"Name": "Crate", "Shape": {}, "Solid": "AsSeen", "RigidBody": "Dynamic", "Transform": {"translation": [3, 2, 0]}}}'
locus do '{"do": "set", "id": 2, "component": "Transform", "path": "translation.z", "value": -2.5}'
locus do '{"do": "undo"}'
locus do '{"do": "scripts"}'               # each script's state and last error, with line and column
locus do '{"do": "save"}'                  # to the file it came from
locus do '{"do": "quit"}'
locus run playtest.jsonl                   # its own engine; stops at the first line that fails
```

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

`Follow` on a camera has it follow an entity and turn about it by the action `look`. Its `Orbit` has the `yaw` that a `Steer` takes as its `heading`, and the `pitch`.

An `Instance` shows another scene file below its entity: `{"Instance": "scenes/coin.bsn"}`. A change of that file shows wherever it stands. `query` gives the ids of what is in it; changes you make there are kept in the scene around it.

A `Model` does the same with a glTF file in `assets/`: `{"Model": "models/tree.glb"}`. Each save from Blender shows at once, also while the game runs. A mesh is `Solid` with `AsSeen`, and `animations` lists what the model can play. An `Animation` beside the `Model` plays one while the game runs: `{"Animation": {"name": "Walk"}}`, with `speed` and `looped` if they are not 1 and true. A new name starts from the beginning, in one step without blending, and a script can set it. Bones and objects of the model move as entities: scripts read their `Transform`, and a `Solid` on one goes along. The engine has each model cooked in the background, in `.locus/`, so that it loads faster and takes less memory; nothing but that depends on it. `locus cook` does it for all models at once.

## Scripts

{guide}

## Input

`input.json` has the player's actions by name, with their keys, mouse and gamepad inputs. Scripts and playtests use the names. `locus do '{"do": "actions"}'` shows them and their values; run `locus types` after a change.

## Signals

An entity's `Connections` say which function is called when it emits a signal, on the script of which entity. `scenes/coin.bsn` has one: `{"signal": "touched", "target": 0, "function": "take"}`. The engine emits `touched` and `parted` (data: the other body's id) and `removed` (data: the components it had); scripts and the `emit` command emit any other. Calls come at the end of the tick, in order. In a scene file, `target` is an id of that file. Check them, also before playing, with:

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

## Mistakes agents make

- Editing while the game plays or is paused: `stop` takes it all back. Stop first, then edit and save.
- `insert` for one field: it replaces the component, and what you leave out becomes the default. Use `set`.
- An action held twice: `pressed` is true in one tick only. Between two presses, `hold` without it and `step` at least one tick.
- A second engine: `locus do` finds the engine if one runs; else name it with `--engine <socket>`. `quit` the ones you start.
- An engine started in another directory: it finds no scripts, as their paths are from where it starts.
- Trusting a script because it was saved: ask `scripts`.
