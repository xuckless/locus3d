# locus3d

A 3D and game engine in Rust on Bevy, with an editor built on Parallax. AI-native: people, scripts and agents drive it through the same typed commands. The engine comes first; no game is made on it yet. Roadmap and status: `TODO.md`.

## Decisions (change only with the owner's say-so)

- **Base:** released Bevy 0.20 crates. A small patch fork only for blockers. One Bevy version, upgraded in one step.
- **GPU:** Vulkan only, on Linux, Windows and Android; macOS through a Vulkan-to-Metal layer. No DX12. Native Metal (and with it iOS) second, web last.
- **Editor:** a Parallax app (`~/Dev/parallax`, crates.io `parallax`). Linux first. Gaps are fixed in Parallax, one PR per concern, by its own `AGENTS.md`.
- **Engine is its own process.** The editor reaches it only through the typed commands that agents and scripts use. A game crash never takes the editor down.
- **Viewport:** Bevy exports GPU frames into a Parallax `LiveImage` (dmabuf on Linux), so the wgpu versions need not match.
- **Entities have lasting ids** (`Id`), kept through undo, play and stop, and saving. Commands name entities by them, never by Bevy's `Entity`.
- **Undo and stop restore snapshots** of authored components, one mechanism for every edit; no command carries its own inverse. A component type is authored when it is registered as such; everything else is derived from those.
- **Commands travel over a unix socket** in the user's runtime directory, never TCP or HTTP, which web pages and other users can reach.
- **Agent friendly, by rule:** whatever a person can do in the editor, an agent can do headless with the same commands. Playtests are repeatable (`hold` and `step`), a scene can be read as text (`query`, `look`, `cast`) as well as seen, and an error says what would have worked.
- **In-game UI** is Bevy UI. Shipped games do not carry Parallax.
- **Physics:** Avian. Fixed-tick simulation, serialisable state, interpolated rendering.
- **Scripting:** one WIT interface to the ECS, two hosts, both hot reloadable. TypeScript/JavaScript first, on embedded V8, for the game's own trusted scripts. Wasmtime components second: Rust, then any language; sandboxed, so also the path for mods.
- **A project that was not made here runs nothing** until a person allows it (`crates/project/src/trust.rs`): whatever new thing builds or starts something for a project asks `trust::is_given` first. No command can allow it, and no file of a project.
- **AI generation** sits behind a provider interface. No paid service is ever required.
- **Networking** comes after 1.0; phase 1 keeps the simulation ready for it.

## Rules

- **Phases in order.** All that is open in the earliest unfinished phase of `TODO.md` comes before anything of a later one. An item is passed over only when it needs what is not here, such as a phone, Windows, a model or the owner's word; say so.
- **Port before write.** Use a crate, else port proven code, else write. Good sources: Bevy, Jackdaw (engine-side parts), Godot, ArtCraft (posing, kitbashing, camera blocking). A ported file names its source, version and licence at the top, and gets an entry in `THIRD_PARTY_NOTICES.md`.
- **Permissive licences only** (MIT, Apache-2.0, BSD, Zlib). Never copy GPL, LGPL or MPL code. ArtCraft's logos and third-party sounds are outside its licence. NVIDIA's DLSS is the one exception: an optional feature, off by default. Nothing of its SDK goes into the repository, CI, our builds, or anything `locus` downloads (`crates/engine/DLSS.md`).
- **Our own licences:** Apache-2.0, unless a nearer `LICENSE` file says otherwise. Examples, demos, snippets and whatever is written into a person's project are MIT-0; the Blender add-on is MIT. An exception gets a `LICENSE` file in its directory and a row in the README's table. Art, sound and fonts are added only with a licence file beside them.
- **Caveman code.** Behaviour is data (tables, enums, config). State is one explicit value with named transitions. Then the simplest thing that works. No duplicate helpers, no single-use helpers, no hidden state.
- Each file opens with one or two lines on what it is for. Comment the why, not the what.
- **Tests check correctness only,** never the machine's speed: fixed work, no elapsed-time or frame-rate assertions. Measurements are run by hand.
- **Compile rarely.** Check edits with `skink code` where it is installed (`edit`, `rename` and `diagnostics` answer with new problems), else rust-analyzer. Build to run something, and then one target and the tests you touched; clippy and all tests once, at the end. Those decide: rust-analyzer reports some errors here that are none.
- **Build with `--workspace` and one target,** never with `-p`: `cargo nextest run --workspace --test commands`, `cargo build --workspace --bin locus-engine`, `cargo run --bin locus-engine`. With `-p` cargo gives the libraries other features, and compiles Bevy again.
- **Many agents, each in a lane:** `tools/lane.sh new <name>` makes a checkout with a branch of its own, and with the builds that are there, so that Bevy is not compiled again. Work and commit there, then `tools/lane.sh land` takes it into the branch `next`. Two agents never work in one checkout. Before you begin, say which files you will change most; what everybody changes (`crates/protocol/src/lib.rs`, `crates/engine/src/lib.rs`, `TODO.md`) gets small edits, landed soon.
- **Heavy jobs by `tools/heavy.sh`,** be it a build, the tests or an emulator: `tools/heavy.sh cargo build --workspace --bins`. It waits for room, and ends only the job that takes too much. Whatever else may grow, such as Blender or a script over many pictures, starts by `tools/capped.sh <GB> <program>`, which does not wait. The engine and the Blender exports do that by themselves. Several agents that compiled at once without it have ended the owner's whole session. Large files go to the disk, not to `/tmp`, which is memory. When the disk fills up, `tools/clean-builds.sh`: a full build of the tests leaves 35 GB each time, and `cargo sweep` does not see them.
- Nothing is pushed or published without the owner.

## Layout

```
crates/protocol  the one list of commands (`Command`), its answers and news, the socket and a client. No Bevy
crates/view      frames to the editor and the pointer back; nothing an agent would need
crates/engine    the Bevy app that carries commands out
crates/editor    the Parallax app; starts an engine process
crates/mcp       MCP server: one tool a command, made from the schema; and the `locus` command line
crates/cook      turns the glTF files of a project into ones that are quick to load, in its `.locus/`. No Bevy; its README has the measurements
crates/soft      cloth, hair and jelly as particles that are held together: one solver on the GPU, and a plain one on the CPU that is its
                 measure in tests, which need a Vulkan driver. No Bevy
crates/notices   the licences of all crates in a program, for `tools/player.sh`
crates/dlss-wgpu, crates/triple-buffer
                 stand in for crates of these names: one that calls NVIDIA unasked, and one that is under the MPL
crates/project   makes a new project, for `locus new` and the editor, and finished games, for `locus package`. No Bevy. Its scene and playtest are those of `examples/runner`
```

## Commands

- `tools/parallax.sh`: first, once, and when its commit changes. The editor is built with a Parallax newer than the last release, in `../parallax-locus3d`; cargo needs it there for every crate.
- `cargo run --bin locus-engine -- [mode] [scene.bsn]`: run the engine, on the demo scene when none is named. No mode opens a window; `--headless` needs no display server, and with lavapipe (`VK_DRIVER_FILES`) no GPU; `--screenshot out.png` saves one picture and exits; `LOCUS_FRAMES=1` says each second how many frames there were and how long the longest took; `--view` is for the editor only. Every mode but `--screenshot` takes commands on `$XDG_RUNTIME_DIR/locus3d/<pid>.sock`. The directory it is started in is the project, with its `assets/`.
- `locus trust examples`, once: else the example is a project from elsewhere, and its scripts do not run.
- `cargo run --bin locus-engine -- --types`, in a project: writes `locus.d.ts`, the typings of its TypeScript scripts, and a `tsconfig.json` if it has none. `examples/runner` is such a project; `locus run playtest.jsonl` in it plays it.
- `cargo run --bin locus-engine -- --cook [target]`, in a project (`locus cook --target <target>` for its users): cooks the models that changed. The engine also does it in the background. Raise `VERSION` in `crates/cook/src/lib.rs` when the same source comes out different.
- `tools/player.sh <linux|windows|android|android-x86_64>`: builds the program that plays finished games there, without editor, cooker and compilers (feature `player`, not `tools`), and the notices of all that is in it; it takes some ten minutes each. Then `locus package --target <target>` in a project makes the game, by `crates/engine/src/pack.rs` and `crates/project/src/package.rs`. A dependency with a licence that we do not take ends `player.sh` with an error.
- `tools/android-check.sh` plays a game on a device or an emulator, by hand; not while something compiles, as an emulator takes 4 GB. The engine reads files by `std::fs` there too: they are unpacked (`crates/engine/src/unpack.rs`).
- When a command, a script function or a component changes, change `crates/project/template` too: it is what agents learn the engine from.
- `cargo fmt --all`, `cargo clippy --workspace --all-targets`, `cargo nextest run`
