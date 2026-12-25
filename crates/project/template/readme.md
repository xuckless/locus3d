# {name}

A game made with locus3d. `locus` and `locus-engine` come from `cargo build -p locus-engine -p locus-mcp` in the engine's repository, in `target/debug`; put that directory on your `PATH`.

- `locus play` plays the game in a window. `locus-engine scenes/main.bsn` opens the scene as it is edited, where no key moves the player until F5 begins the game. W, A, S and D run, Space jumps, the left Ctrl key crouches, the mouse turns the camera. In the window a click catches the pointer, and Escape lets go of it. A gamepad does too.
- `locus run playtest.jsonl` plays it without a window and checks where the player gets to.

| Where | What |
| --- | --- |
| `scenes/` | Scenes. `main.bsn` has a ground, a player, a camera that follows it, a sun, a block with steps and a ramp, a moving platform and a coin, which is an instance of `coin.bsn` |
| `scripts/` | What entities do. Saved changes take over while the game runs |
| `input.json` | What the player can do, and with which keys and buttons |
| `assets/` | Models and textures |
| `game.json` | Not there at first: its name, scene and version for `locus package`, which makes a game to give away (`AGENTS.md`) |
| `playtest.jsonl` | Input, and what must come of it |
| `locus.d.ts` | The engine's types for TypeScript. `locus types` writes it again after an engine update or a change of `input.json` |
| `AGENTS.md` | How to work on the game, for AI agents and people alike |

The game is yours: the files it started with are MIT-0, so nobody has to be named and you choose its licence.
