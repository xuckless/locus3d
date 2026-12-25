# Roadmap

Decisions and rules are in `AGENTS.md`. Each phase ends in something you can run. Correctness is the gate; tuning comes in phase 7.

**Where it stands, 24 December 2026.** Work is stopped. Whoever goes on takes the phases in order: all that is open in phase 2, then phase 3, and so on; nothing of a later phase before an earlier one is done, but for what needs something that is not here (a phone, Windows, a model). All 380 tests passed on this state but for the last fix, in phase 7. Not finished:

- GitHub's run fails in one test, `both_solvers_go_the_same_way` in `crates/soft/tests/same.rs`: on the software Vulkan driver there the cape is 0.3 mm from the plain solver after 5 ticks, more than the test allows. Not looked into.
- Branch `effects`: particles by lamps, haze and walls (phase 5), half done and not built.

## Phase 0: Reset and spikes

- [x] Archive the Three.js/Odin code, clear main
- [x] Cargo workspace; Vulkan-only Bevy window with a saved screenshot
- [x] Editor spike: a Bevy process shown in a docked Parallax panel, with resize, mouse input, a translucent toolbar on top, engine killed and restarted; input lag measured. Go, on NVIDIA and Wayland (`spikes/viewport/README.md`)
- [x] Script spike: one WIT interface, a TypeScript script on Lumen and a Rust component on Wasmtime, both hot reloaded; Lumen measured against JavaScriptCore and QuickJS. The design holds; Lumen was fastest at nothing, so the JavaScript engine is open again (`spikes/scripting/README.md`)
- [x] JavaScript engine: V8. It passes every test of the script host, and an endless loop ends with an error. It has no prebuilt library for Android
- [x] Ragdoll spike: PD-driven joints following an animated pose in Avian. Go, with two open failures carried to phase 3 (`spikes/ragdoll/README.md`)

**Exit:** every spike has a written result, and `AGENTS.md` is amended where one failed.

## Phase 1: Playable loop

- [x] Typed command protocol over a private socket: query, spawn, edit, undo, play, screenshot. One schema for editor, scripts and agents
- [x] MCP server over that protocol; headless runs, without a display and, on a software Vulkan driver, without a GPU
- [x] `locus` command line: the same commands for agents without MCP, and playtest files that CI can run
- [x] `locus new`: a project with a scene, a playtest and an `AGENTS.md` that teaches an agent the engine, its commands and its scripts; every example in it is run by a test
- [x] Editor: hierarchy, inspector, console, viewport with picking and gizmos
- [x] Editor: start screen, projects, asset browser, script errors where they belong
- [x] Viewport: four-buffer ring, engine off by itself when the editor goes, a heartbeat for a frozen engine, drags that leave the panel, the editor's GPU chosen by name (never tried on a machine with two). Memory does not grow with resizing
- [x] Viewport: orbit, pan, fly and zoom to the pointer; models dropped where the pointer is; the game gets the keys, Shift+Esc gives them back
- [x] Dmabuf handover between the processes, with Parallax at commit bf147518 until its next release (`tools/parallax.sh`). AMD and Intel not tried
- [x] Script editor in the docks, on Parallax's code editor: errors at their place, completion from the project's typings. A language server later
- [x] Scenes in BSN: save and load
- [x] Scenes in scenes (Godot's workflow): an instance keeps only what differs from its file
- [x] Signals: an entity's signal calls a function of another entity's script; connections are data in the scene. The engine emits touched, parted and removed
- [x] Fixed tick (60 Hz) with interpolation; the same playtest gives the same state (seen on one machine)
- [x] Both script hosts in the engine, with hot reload, typings made from the schema and an example (`examples/runner`)
- [x] Script templates for a new project: TypeScript, or Rust with `--rust`
- [x] Input actions as data in `input.json`: contexts, rebinding, deadzones, rumble (bevy_enhanced_input). Not tried with a real gamepad
- [x] Input actions in scripts, with typings of the project's own names

**Exit:** edit a scene, press play, change a script while it runs. An agent can do the same through MCP.

## Phase 2: Blender bridge and asset cooker

- [x] Blender add-on (`blender/`): export on save and headless, the engine's components edited on objects
- [x] The engine's half: a new version of a model shows at once, also mid-game; components read from models, a model's nodes as entities, `Solid` from a mesh, animations by name
- [x] Models in the editor: their nodes in the tree, their animations in the inspector
- [ ] Which way a node faces: only the whole model is turned to the engine's forward (-Z); a script on a node goes forward along +Z
- [x] Live link: an object dragged in Blender moves in the running game, by the command `live`; meshes and bones come with the save
- [x] Cooker (`crates/cook`): tangents, BC7 and ASTC textures with mips, ordered meshes; in the background, or `locus cook`. Textured models load about five times faster. ASTC seen in an emulator, not on a phone
- [ ] Cooked collision BVHs: a mesh `Solid` of 2 million triangles stops the main thread for 1.8 s. Zero-copy meshes and meshlets when a measurement asks for them (phase 4)
- [x] Many characters, their skins: the cooker gives each mesh a skin of only the bones it uses. A frame of 40 Rains takes 23 ms, not 50 (`crates/cook/README.md`)
- [x] Many characters, of fewer entities: a model keeps the places of its bones in one component (`Bones`), and a bone becomes an entity only when something changes it, hangs on it or holds it. `LOCUS_BONES=entities` has all be entities. Before it, 160 walking Rains seen from afar took 104 ms a frame, and 21 without entities for their bones; what it brings by itself is not measured yet (phase 7)
- [x] Rigs from Blender: a Rigify character arrives as its deform bones, within 0.04 mm of Blender's; every action by name, shape keys, constraints baked
- [x] Nodes that glTF can't express baked to textures. OpenPBR/MaterialX when a material needs it (`blender/README.md`)
- [x] Physics from Blender: colliders, masses and joint limits on bones. The limits wait for the ragdoll
- [x] Vertex masks, for the cloth of phase 5: the pin group of a Cloth modifier or a vertex group named Pin

**Exit:** save in Blender, see it in the running game.

## Phase 3: Character

- [x] Kinematic controller (`Character`, steered by `Steer`, its state in `Stance`): slopes, steps, platforms, pushing, crouching; `Trigger` volumes
- [x] Playing an action by its name, the same pose at the same tick in every run
- [x] Third-person camera (`Follow`, `Orbit`): turned by mouse and stick, stays out of walls
- [x] The pointer caught in the engine's own window while a camera turns by it. Not in the editor's view: Parallax can't yet
- [x] Animation graph and blending, root motion, foot IK by raycast; tried on Blender Studio's Rain, on stairs and slopes
- [x] Active ragdoll (`Ragdoll`): follows the animation by its muscles, staggers, falls, lies still, gets up; bodies by themselves for Rigify and CloudRig, tried on Rain, down stairs
- [x] Joint limits of our own, as Avian's spherical ones measure wrong
- [ ] A knee goes up to 24 degrees past its end when the body lies on it
- [ ] Report those to Avian: swing is measured on the wrong axis, twist is distorted at large swing (`spikes/ragdoll/README.md`)
- [x] What 12 substeps cost: 0.1 ms a tick without, 1 ms with 20 ragdolls; only while one is awake (`spikes/ragdoll/README.md`)
- [ ] A `Character` on one box of 5 km loses the ground for single ticks, near the middle too; it rises 1 mm and stands again. The normal that comes back wobbles by up to 1.5 degrees, once by 19. On a box of 400 m it does not; it is the shape cast against a very large form (parry), not the moving zero
- [ ] Motion matching

## Phase 4: World and look

Begun: terrain and sky (branch `world`).

- [x] `Environment`: exposure, a sky that gives light, tone, contrast, occlusion and antialiasing, for every camera of a scene
- [x] Skies: a picture (HDR, EXR) or an atmosphere with the time of day by the sun; bloom; haze by distance
- [x] Materials as files (`.material.json`): pictures for colour, normal, roughness, metallic, occlusion, emission and height; tiling in metres on a `Shape`, in place of what a `Model` says for any part of it, cooked for the GPU
- [x] Surfaces of a terrain by material file, as walls have; `Scatter` only where a surface is painted
- [x] Materials in the editor: a new one from the assets, its fields in the inspector below a sphere that follows them, dropped on a thing in the view or the tree, and undo for all of it, by the command `set_material`
- [ ] Materials, further: coats, cloth and glass; a material that is renamed keeps its users
- [x] Softer shadows and contact shadows with `Temporal` edges; without, their noise is seen
- [ ] Sun shadows that widen with distance: Bevy has them only behind an experimental feature (`experimental_pbr_pcss`)
- [ ] Skin that light goes into: Bevy 0.20 has none. Its light through thin things (`diffuse_transmission`) gives hands and wrists patches with hard edges and leaves ears as they were; it is for leaves and paper, and worth a field of the material file for those
- [x] Terrain: a heightmap with up to four surfaces mixed by a weightmap, finer near each camera, and Avian's heightfield as its `Solid`
- [x] Sculpting and painting a terrain as commands, a stroke being one edit; its files show their changes by themselves
- [x] Brushes in the editor's view for sculpting and painting, with a ring on the ground
- [x] `Scatter`: copies of a `Model` by density, slope, height and seed, which follow the ground
- [ ] Terrain, further: scatter from Geometry Nodes; `locus cook` makes the pictures of its surfaces beforehand, which the engine now does the first time it shows them; brushes/CSG ported from Jackdaw
- [x] The cells drawn in the editor's view, by whether they are loaded, while a `Cells` or something in it is chosen
- [x] Streaming: a world cut into cells by a grid (`Cells`), in files of their own; loaded and let go around whoever looks or plays, read on other threads, made a few milliseconds a frame; ids, references, signals, undo and saves hold across cells
- [x] Terrain in tiles (`split_terrain`): each in a cell, with its own pictures; no gap or seam at their borders, one brush over all
- [ ] Streaming, further: putting a full cell of a running game away takes up to 6 ms at once; `Cells` in an `Instance`
- [x] Levels of detail for every model, made by the cooker and chosen by the error in pixels; a figure is one mesh with few bones far away
- [x] Cells that are away are seen as one mesh each (HLOD), ground, buildings and trees, simpler with each doubling of the distance; leafy trees in them as four pictures on two crossed squares. Made beside the game and kept nowhere
- [x] The copies of a `Scatter` are drawn as patches: by themselves near the eye, else all of a patch as one mesh, simpler with each doubling of the distance. A forest of 55 000 trees is 9 000 entities, not 113 000
- [ ] Far things, further: characters that stand in a cell that is away are not seen
- [ ] The ground changes a little when a cell comes: by about 2 of 255 darker and 4 less blue, as the far one has no occlusion picture, and rock gets its relief at once. A short blend would hide it
- [x] Large coordinates: no shaking 100 km from the middle, in physics and picture. The engine's own zero moves along with the camera (`origin.rs`), unseen from outside; `big_space` would have made every Transform another, and Avian does not know it
- [ ] Virtual textures: only the parts of a picture that are seen are in memory, within a budget
- [ ] Meshlets on the desktop, made by the cooker, for models of millions of triangles
- [x] Ray tracing on the desktop, as the choice `rays` of an `Environment`, plain where the GPU can't: light that bounces and reflections. `bevy_solari` holds what the rays meet; following them, with the lamps, and the denoiser are ours (`crates/engine/src/rays/`), as Solari's own light knows no lamps, needs a denoiser and would leave figures out. About 1.5 ms on an RTX 5060 at 1920 by 1080 in a room
- [ ] Rays, further: figures get bounced light and throw none, and are not in mirrors; leaves count as whole cards; what is farther than 120 m is met by no ray; a mirror in motion blurs; the sun's shadows still come from its map
- [x] `upscaling` in an `Environment`: the scene drawn smaller and made large again, in the plain way on every GPU
- [x] DLSS (`crates/engine/DLSS.md`), behind the feature `dlss`: its upscaling and DLAA, and its ray reconstruction in place of our own evening out of `rays`. Off by default in all, and it calls nobody unasked. Tried on Linux with an RTX 5060
- [ ] DLSS on Windows and in motion with mirrors
- [ ] DLSS 5, neural rendering, when it is public: it will ask for the colour, motion vectors, a mask of where it may paint and how strongly
- [x] Android, plain raster (`locus package --target android`): an APK of a project without Gradle, its files unpacked on the first start; textures in ASTC; a lighter `Environment`; a stick and turning by touch; Rust scripts compiled when it is packed. Terrain in tiles with its ground cooked, a `Navigator`, an animated model and a ragdoll run there too. The library is 106 MB, and 38 MB when it is sent. Seen in an emulator on a desktop's GPU (`tools/android-check.sh`), never on a phone
- [ ] Android on a real phone: the drivers of Adreno and Mali, how fast and how warm, whether multisampled edges cost as little as they should, notches, sound. No gamepads: gilrs has none there. When Android ends the activity, as for a new theme, the game ends too and has to be started again
- [ ] TypeScript on Android. Until then a script says that it can't run. Two ways, of which the first is recommended:
  - V8 of our own: the `v8` crate takes a library that was built elsewhere (`RUSTY_V8_ARCHIVE`). It has to be built from source for arm64, and for x86_64 for the emulator, whenever the crate's version is raised, on a machine for that and not on ours. The crate's own script for it is reported broken (issue 1895, PR 2086). Then nothing in the engine changes but one condition in its `Cargo.toml`, and scripts count as on the desktop
  - QuickJS (`rquickjs`, with its `bindgen` feature): a second `js.rs` and `js_values.rs` of some 700 lines beside the same table of functions. An interpreter, 14 times slower on bulk work; `Math.sin` and others differ in their last bits, so a replay does not hold between desktop and phone, and scripts have to be tested on both (`spikes/scripting/README.md`). Worth it only if V8 can't be built

## Phase 5: Simulation and effects

- [x] GPU solver (XPBD), in ticks, with the CPU as its measure in tests: distance, bend, volume and pins; the same input settles in the same way (`crates/soft`)
- [x] Cloth: capes, skirts, flags; pinned by a vertex mask from Blender; against bone colliders, the world and itself; wind; torn when asked
- [ ] Cloth against the walls of solid models, and one cloth against another; its cost in a crowd
- [x] Hair: strands from Blender's hair curves, guides simulated and the rest following; drawn as strands with their own light, as wide ribbons far away and on Android
- [ ] Hair, further: pictures for its colour; its cost in a crowd
- [x] Jiggle: chains of bones for ponytails, tails, ears and scarves, by the component `Jiggle`, on the CPU, for any rig; they keep off the body and the ground
- [x] Jiggle set up in the editor by a click on a bone
- [x] All three: set up in the editor and by commands, asleep when still or unseen, whole after a teleport, and together with the ragdoll; a loaded game begins them anew
- [x] Particles as files (`.effect.json`, on Hanabi): sparks, dust, smoke, fire and the trail of a weapon, by the component `Effect` or once by `burst`; on the ground, lit by the sun and the sky; the same in every run, but for the order in which clouds cover each other
- [ ] Particles that point lights and shadow maps light, that haze covers, and that walls stop as well as the ground
- [x] Sounds: the component `Sound`, or once by `play_sound`; from where they are by HRTF (Firewheel), dull behind walls, on buses; played by any signal, such as "struck", which says where a body or a bone of a ragdoll struck and how hard; read by `sounds` and recorded by the ticks with `record_sound`
- [ ] Sound on Windows and Android: so far it is only heard on Linux
- [ ] Reverb by the room, with ray casts

## Phase 6: NPCs and AI creation

- [x] Navmesh (navmesh-rs, Recast and Detour in Rust): made in the background from what is solid and from terrain, by tile, and anew where the world changed; areas with a cost, links for jumps and doors, several sizes of walker; shown in the editor
- [x] Finding a way and avoiding each other (after DetourCrowd), steering the same `Steer` as a player; crowds
- [x] Senses: sight by cone and ray, touch, and hearing, from the sounds that play; what was noticed is remembered and fades
- [x] Behaviour as files: trees and utility scores, with actions and conditions in scripts; what an NPC thinks can be read by a command and seen in the editor; the same in every run
- [ ] Local models, in a process of their own, never waited for by a tick: dialogue as a stream, choosing among actions that exist, vision; answers recorded, so that a playtest repeats without a model; works without any model, and none is shipped or fetched unasked. Built and tested with a stand-in that answers from a file, and llama.cpp's server as far as it goes without a model (b13683: it starts, takes our key only, and says why a file is no model). Not tested, as no model is there: that a real one loads and streams, keeps to the grammar of its choices, takes a picture, stops when nobody listens, and what it takes of memory beside a game. On Android there are only recorded answers yet
- [x] Staging, after ArtCraft's idea and without its code, which is for Three.js: limbs that reach, poses as files, mirrored and in part; sockets where the pieces of a kit meet, steps for the gizmo, things put down on what is below, a scene file made of what was put together; looking through a camera, framing by the kind of shot, and `Shots` that cut between cameras. In the editor and by commands
- [x] Staging, further: cameras that glide from shot to shot, and a `Timeline` with keys for any field of any entity, to the tick; in the editor its panel, where a moment is looked at and what is moved in it gets keys
- [x] Text or image to 3D mesh and textures through the cooker, behind a provider interface: `make_model`, and in the editor's asset browser. The provider is a program of the person's own, named by `LOCUS_GENERATOR`, or a stand-in. The licence is noted beside each model
- [ ] The same with a real generator, which none has tried yet: how long it takes, what it takes of memory beside the engine, and whether size and direction of its models need mending

## Phase 7: Ship 1.0

A game made on the engine is not part of this for now. Each feature is proved by a test and an example instead.

- [x] Game UI and HUD as components of entities: boxes, words, bars, buttons, sliders, menus and what is pinned to a place in the world; read as text by `interface` and pressed by `press`; focus by keys and gamepads, fingers; words in languages by Fluent files, with a fallback. Menus are in saved games and in replays
- [ ] Game UI, further: fields to type into; scripts written from right to left; boxes moved by hand in the editor's view; what appears and goes eases; letters beyond Latin, Greek and Cyrillic need a font of the project's
- [x] Saved games: a game as how it differs from its scene, so an old one goes on in a newer scene; cells that are away are in it; a script keeps its variables by `saving` and `loading`. Replays: what went into each tick, played again and compared entity by entity. The ways of walkers and the steps of behaviours begin anew after a load; particles are not kept
- [ ] Profiler: CPU flamegraph, GPU pass timers, memory, physics wireframes
- [x] A project that came from elsewhere builds and starts nothing until a person allows it, in the editor or by `locus trust`: no script in any language, and no language model. One that was made here is allowed; the list is the person's own file, outside of every project (`crates/project/src/trust.rs`)
- [x] Packaging: `locus package` makes a finished game for Linux, Windows or Android, without editor, cooker and compilers, its files cooked and compiled, with the licences of all that is built in, collected by a tool of ours that refuses copyleft. The game begins when its files are loaded and the GPU's programs are compiled. Played: the runner on Linux and in an Android emulator
- [ ] Packaging, further: the program for Windows is only type-checked, as a linker (`lld-link`), the libraries of Visual Studio and V8's archive for it are missing here; a phone; a program for Linux needs the glibc of the machine that built it, so it is to be built on an old one. Bevy gives wgpu no cache for pipelines, so nothing compiled is kept for the next start but what the driver keeps
- [ ] The program that plays finished games (`tools/player.sh`), on the state with all merged: it did not compile, as the making of models called the cooker, which it leaves out. That is mended, but it was not built to its end nor played since; packages were played before cloth, timelines and hair
- [ ] Performance pass, on a quiet machine: all scenes, a crowd of 100 Rains, cloth and hair in a crowd, `rays`; docs and script templates

## After 1.0

- [ ] Networking: prediction, reconciliation, lag compensation, delta snapshots (Lightyear)
- [ ] Native Metal, iOS; then web export
- [ ] OpenUSD, more script languages, path-tracing mode
