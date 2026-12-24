# locus3d

A 3D and game engine in Rust, on [Bevy](https://bevy.org), with an editor built on [Parallax](https://github.com/xuckless/parallax). Scripts in TypeScript or anything that compiles to a WebAssembly component. Every editor action is a typed command an AI agent can use too.

Early: see the [roadmap](TODO.md). Contributors, human or agent, start with [AGENTS.md](AGENTS.md).

```sh
tools/parallax.sh                  # the Parallax that the editor is built with
cargo run -p locus-engine          # the engine in a window
cargo run -p locus-editor          # the editor; it needs the engine built
cargo run -p locus-mcp --bin locus -- new mygame
```

## Licences

Unless something says otherwise, everything here is under the [Apache License 2.0](LICENSE). A `LICENSE` file in a directory is that exception: it holds for the directory and all below it, and the nearest one counts.

| What | Licence |
| --- | --- |
| The engine, the editor, the tools and all the rest | [Apache-2.0](LICENSE), with [NOTICE](NOTICE) |
| [`examples/`](examples), demos, and code snippets in any documentation | [MIT-0](examples/LICENSE): use them as you like, without naming us |
| [`crates/project/template/`](crates/project/template), and every file `locus new` or the engine writes into your project, such as the starter scenes and scripts, `locus.d.ts` and the script SDK | [MIT-0](crates/project/template/LICENSE) |
| [`blender/`](blender), the Blender add-on | [MIT](blender/LICENSE) |
| [`crates/engine/fonts/`](crates/engine/fonts), Fira Sans, the font of a game that brings none | [SIL OFL 1.1](crates/engine/fonts/LICENSE) |
| Code from other projects | its own, in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) |

A game you make is yours, under whatever licence you choose. Art, sound and fonts say their licence where they are. The name locus3d and its logos are not licensed for use as your own.

Until 2026-12 this repository was a Three.js replacement; that code is at the tag `threejs-odin-final`, under the MIT licence it had.
