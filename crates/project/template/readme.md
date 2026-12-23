# {name}

A game made with locus3d. `locus` and `locus-engine` come from `cargo build -p locus-engine -p locus-mcp` in the engine's repository, in `target/debug`; put that directory on your `PATH`.

- `locus-engine scenes/main.bsn` opens the scene in a window; the editor or `locus do '{"do": "play"}'` starts the game. W, A, S and D run, Space jumps.
- `locus run playtest.jsonl` plays it without a window and checks where the player gets to.

| Where | What |
| --- | --- |
| `scenes/` | Scenes. `main.bsn` has a ground, a player, a block, a sun and a camera |
| `scripts/` | What entities do. Saved changes take over while the game runs |
| `assets/` | Models and textures |
| `playtest.jsonl` | Input, and what must come of it |
| `locus.d.ts` | The engine's types for TypeScript. `locus types` writes it again after an engine update |
| `AGENTS.md` | How to work on the game, for AI agents and people alike |
