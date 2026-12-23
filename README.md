# locus3d

A 3D and game engine in Rust, on [Bevy](https://bevy.org), with an editor built on [Parallax](https://github.com/xuckless/parallax). Scripts in TypeScript or anything that compiles to a WebAssembly component. Every editor action is a typed command an AI agent can use too.

Early: see the [roadmap](TODO.md). Contributors, human or agent, start with [AGENTS.md](AGENTS.md).

```sh
tools/parallax.sh                  # the Parallax that the editor is built with
cargo run -p locus-engine          # the engine in a window
cargo run -p locus-editor          # the editor; it needs the engine built
cargo run -p locus-mcp --bin locus -- new mygame
```

MIT, see [LICENSE](LICENSE). Until 2026-12 this repository was a Three.js replacement; that code is at the tag `threejs-odin-final`.
