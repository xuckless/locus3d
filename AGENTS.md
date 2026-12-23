# locus3d

A drop-in replacement for Three.js: same API, engine written in Odin, shipped as WASM, rendering off the JS main thread. Goal: 100% interoperability with `three` (pinned baseline **r187 / 0.187.0**) while being faster and lighter, so that choosing Three.js is the worse option. Roadmap and status live in `TODO.md`.

## Decided architecture (do not re-litigate; change only with the owner's say-so)

- **Language**: Odin for the engine. TypeScript for the JS facade package. No Rust in the core. One exception, approved by the owner: the lazy GLSL translator chunk is built from naga (Rust). Package users must never need Rust: the npm package ships that chunk prebuilt, and only contributors rebuilding the chunk need the toolchain (installed project-locally under `tools/toolchain/`).
- **Threading**: engine runs in a Worker with OffscreenCanvas + SharedArrayBuffer when the page is cross-origin isolated. Without isolation it falls back to the same module on the main thread. Both paths must work.
- **State model**: Three-compatible JS classes are facades over typed-array views into engine memory. `mesh.position.x = 5` is a memory store plus a dirty bit, never a WASM call or a postMessage. Math classes (`Vector3`, `Matrix4`, ...) stay pure JS.
- **Sync queries**: a second instance of the same WASM module runs on the main thread over the same shared memory, exposing read-only query/math entry points (raycast, bounds, world matrices). One implementation, in Odin.
- **Frame handoff**: `renderer.render()` commits a snapshot of dirty state and wakes the worker. The worker never reads memory the main thread is mutating.
- **GPU**: WebGPU first (`vendor:wgpu`, WGSL). WebGL2 backend behind the same RHI, built at the start of Phase 2 (owner's decision, 2026-11-18: Firefox on Linux has no WebGPU by default); from then on renderer features land on both backends. Nothing above `core/rhi` may call a GPU API directly.
- **Custom GLSL** (`ShaderMaterial`, `onBeforeCompile`): a lazy-loaded GLSL-to-WGSL translator chunk, fetched only on first use. Built-in materials are hand-translated WGSL and never pay for it.
- **Loaders**: native Odin in the worker, translated from Three.js / wamr3d, behind the unchanged Three loader API.
- **Lifetime**: `dispose()` behaves exactly as in Three.js; `FinalizationRegistry` frees engine slots for facades that were garbage-collected without it.
- **Packaging**: npm `locus3d` with the same export map as `three` (`locus3d`, `locus3d/addons/*`), usable via `"three": "npm:locus3d"`. Typings must satisfy `@types/three`.
- **Extensions** (collision, physics, auto-batching, ...) live in a separate `locus3d/x/*` namespace. The three-shaped surface stays pure.
- **Numeric precision (S9)**: facade-visible transforms (`position`, `quaternion`, `scale`, `matrix`, `matrixWorld`) are f64 in every shared State copy (schema alias `Real`) so reads equal Three's doubles; the engine derives f32 GPU data camera-relative (evidence: `bench/results/s9-precision.md`, `bench/results/s4-*`).
- **Accepted deviations from Three.js**: async engine start (`init()`; `render()` before it holds the newest frame, see deviations) and async variants of GPU readbacks. Every other deviation is a bug; record it in `tests/compat/deviations.md` (copied into `COMPAT.md` by `pnpm compat`).

## Layout

```
core/            Odin engine, platform-neutral (math, scene, render, rhi, shaders, loaders, query)
platform/web/    WASM entry points, worker bootstrap, JS glue
js/              TypeScript facade package (three-shaped exports, addons)
ref/             Pinned checkouts of three and wamr3d. Read-only, gitignored.
tests/           Unit tests (Odin + TS) and visual pixel-diff scenes
bench/           Benchmarks vs Three.js (run before releases, not in CI)
```

## Rules

- **Three.js is the behavioral source of truth.** When Three.js and wamr3d disagree, match Three.js. wamr3d is a reference for how to structure a WASM port, not a spec.
- **Translate, don't invent.** For anything Three.js already does (math, shader chunks, loader parsing, defaults, edge cases), port from `ref/` and keep names recognizable. Start each translated file with a comment naming its source path and version.
- **Licensing**: both sources are MIT. Keep their copyright notices in `THIRD_PARTY_NOTICES.md` whenever code or shaders are copied or translated.
- **Hot path stays off the main thread.** Main-thread work per frame is: user code, facade writes, the commit. If a change adds a per-frame main-thread walk, allocation, or WASM call per object, stop and rethink.
- **Shared-memory layout is an ABI.** Field offsets are defined once and generated for both Odin and TS; never hand-write an offset on either side. Views must survive memory growth.
- **No per-frame allocation** in the engine; use arenas and pools. Odin: explicit allocators, no hidden `context.allocator` use in hot paths.
- **Core stays platform-neutral**: nothing under `core/` imports browser or JS specifics, so a native build stays possible.
- **Every feature lands with** an Odin or TS unit test and, if it draws pixels, a visual scene diffed against Three.js. Add the feature's row to `COMPAT.md`.
- Tick items in `TODO.md` as they land; add newly discovered work there rather than in new planning files.

## Multi-instance rules (proven in `spikes/s2-shared-memory/`; breaking any of these corrupts memory)

- **Order**: the worker instance is created and fully initialised before the main instance exists. Engine init runs once, in the worker; build with `-no-entry-point` and never run `_start` or `@(init)` procs from main.
- **Own stack and TLS**: before any other call, each extra instance gets its own stack (`__stack_pointer`) and TLS block (`__wasm_init_tls`). Region addresses come from `abi_*` exports, never from JS constants; sizes come from the generated ABI.
- **Main instance is read-only**: it writes only its own out-param slots, stack and TLS. It never allocates, never grows memory, never waits (`wait32` traps on main), and reads worker-written data only through a published snapshot.
- **Main JS writes only main-owned state**: the live copy of pool chunks, snapshot copies and dirty bits of a commit buffer it owns (frame protocol), matrix entries in that buffer's matrix list, and `Pool_Table.wanted`. It takes slots (free list, then bump) only inside chunks the engine instance has published (`chunk_count` read with acquire); it never allocates chunks or grows memory. Engine-private state (render copies, graph, world matrices) is read from main only by test probes while the engine is idle.
- **No package-level `@(thread_local)`**: Odin emits it as a plain shared global on wasm. That includes `context.temp_allocator`; do not use it. Pass per-instance state explicitly.
- **Allocator**: Odin's default wasm allocator is unsafe across instances (its unlock can spin forever). Only the worker instance allocates; any future extra worker threads use per-thread arenas.
- **Memory**: one shared memory with a large reserved maximum, grown lazily by the engine instance (`pools_grow` on every wake: chunks of fresh `memory.grow` pages, address published before count); chunks never move. Shared views are plain views over `memory.buffer`, re-created when a new chunk lies beyond them (they never detach; length-tracking views are slower on the write path). Non-shared uses `memory.toResizableBuffer()`, else a memory created at its maximum (chunks then come from the heap).
- **Build flags** for shared builds: `-target:js_wasm32 -no-entry-point -target-features:atomics,bulk-memory` plus linker `--import-memory --shared-memory --export-table` and the `__stack_pointer`/TLS exports. Odin's `odin.js` assumes `window`; the engine ships its own explicit import table instead.
- Wasm out-of-bounds bugs crash Playwright's default headless shell as "Target crashed"; rerun with `channel: 'chromium'` to get the real trap.

## Runtime foundation (Phase 0; code in `js/src/runtime/`, `platform/web/`, `core/{abi,scene,frame,drawlist,rhi,render}`)

- **Shared-memory ABI**: `tools/layout/schema.ts` is the only source of every shared record, enum and capacity (generated into `core/abi/abi.odin` and `js/src/abi/abi.ts`); the dirty-record id encoding lives in `js/src/runtime/record-kinds.ts`. The engine's `abi_*` exports are link-time addresses of statics only (`js/src/runtime/addresses.ts`). Chunks and group arrays are 64-aligned: V8's `copyWithin` on a SharedArrayBuffer is ~8x slower when source and destination are not 8-byte co-aligned.
- **Pools (S5 follow-up)**: object/material/geometry records live in pools of 4096-slot chunks (groups: position, quaternion, scale, node; copies: live, snapshot per commit buffer, render; dirty bitmaps per buffer). Handles are global slot + 1 with a generation in the node record; parent links carry the parent's generation. Main keeps a spare chunk ahead (`pools.ts`); a full pool leaves objects unbound (never blocks) and a catch-up commit binds them once the engine has grown it. Collected objects release their slots through a FinalizationRegistry (`core/object-binding.ts`).

- **Run modes** are one declared state, picked by `MODE_TABLE` in `js/src/runtime/modes.ts`: `worker-shared` (cross-origin isolated + SharedArrayBuffer + OffscreenCanvas + WebGPU) or `main-single`. Each mode pairs with a build variant and memory plan (`memory.ts`); a wasm memory import fixes shared vs non-shared, hence two link variants of the same code.
- **Frame commit (S6)**: the protocol and its transition table live in `js/src/runtime/frame-protocol.ts` and nowhere else (the state values are the schema enum `Commit_State`). Two commit buffers whose ownership moves by Atomics CAS/store; main never blocks, the engine renders only from its render state.
- **State records**: facades write live records in engine memory (`records.ts`); every write stores 1 into the record's dirty cell and its block flag (`dirty.ts`: two unconditional stores, no list; measured in `bench/results/s4-write-path-*`), and each cell has a home dirty set (one per rendered root, plus a global and an orphan set). `render()` scans flagged blocks only and copies the dirty records homed in the scene root's set or the global set into a commit buffer (adjacent records as one run, plus dirty bits), never other roots' transforms: deferred world matrices depend on that. Objects are detached (own storage) until the first render reaching them binds them.
- **World matrices**: deferred, see the DESIGN block in `js/src/core/world-matrix.ts` (main computes three's values lazily per object; the engine recomputes forced objects in dirty subtrees, bit-identical; main sends every other matrix as matrix entries).
- **Renderer core** (Phase 2 step 1): `js/src/renderers/Renderer.ts` is the one facade behind `WebGLRenderer` and `WebGPURenderer`; where three's two renderers differ is one table on each side (`renderer-profiles.ts`, `core/render/facade.odin`). `render()` fills the frame record (camera matrices, viewport/scissor in top-left device pixels, clear state, fog, flags) and commits; materials are synced per render (`material-binding.ts`: state live, program features latched per `version`), render callbacks run on main around the commit (`render-callbacks.ts`). Engine: `core/drawlist` builds three's render list (visibility, layers, groupOrder, frustum culling with bounding spheres, opaque/transmissive/transparent, both facades' sorts, one item per geometry group) with f32 model-view matrices computed in f64; `core/render` turns items into draws (two-pass DoubleSide, override material, merged instancing), picks pipelines from a declarative cache (`pipelines.odin`, `state.odin`, WGSL in `core/render/shaderlib/` with override constants as variant keys) and encodes the scene pass plus, for three/webgpu's sRGB output, the linear RGBA16F frame buffer's output pass. Visual scenes for every feature run with both facades (`tests/visual/scenes.ts`).
- **Vertex and index data**: see the DESIGN block in `js/src/core/geometry-binding.ts`. Attribute arrays stay in JS; at `render()` changed sources are copied into the commit buffer's staging chunks with an upload list (`js/src/runtime/uploads.ts`, budget `STAGING_BUDGET_BYTES`), which the engine writes into one GPU buffer per source (`core/render/geometry.odin`) while it owns the buffer. Attribute slots (pool `Attribute`, generation per slot) and GPU buffers are released on `dispose()` or collection; stale references make the engine ask main to rebind through the geometry request ring. There is no vertex arena.
- **wgpu.js**: used unmodified through `js/src/runtime/wgpu.ts` (memory adapter safe on shared and resizable buffers; surface lookup via factory parameters, no global shims).

## Build-out mode (temporary; owner's rule from 2026-11-18, in force from Phase 2 until the roadmap's feature phases are complete)

Rapid, sprint-heavy build-out: copy it, improve it, and build it all the way first.

- **Build breadth first.** Translate and implement the next roadmap feature, prove it is correct, move on. Do not stop to optimise, re-architect for speed, or polish something that already works to spec.
- **Correctness is still the gate.** Every feature lands up to spec: unit/differential tests against three, a pixel-diff scene if it draws, all existing checks green, and reviewed enough to work properly. The code ruleset below applies in full; speed of delivery is not an excuse for undocumented, implicit or duplicated code.
- **No extensive benchmarking during build-out.** Do not run or wait on benchmark suites, stability loops or load tests as part of feature work. A quick sanity check that nothing became pathological is enough; note a suspected performance problem in `TODO.md` under Phase 8 and keep building.
- **Performance work happens at the very end** (Phase 8): benchmark extensively against three.js, then fix and improve existing code until it is better than three.js everywhere. Known performance debts are recorded, not chased, until then.
- Do not design in a way that makes that later work impossible: keep the decided architecture (off-main-thread engine, facades over shared memory, no per-frame main-thread walks).
- Remove this section when Phase 8 starts.

## Code ruleset (owner's rules; apply to every change, Odin and TS)

- **Declarative first.** Describe what exists as data (tables, schemas, enums, struct literals, explicit maps from input to output) and keep the code that interprets it small and obvious. Prefer a visible table over branching logic that encodes the same thing.
- **No implicit state machines.** State is never spread across booleans, call order, or "this must run before that" conventions. When something has states, name them in one enum/union, keep them in one place, and write transitions as an explicit table or a single switch. Derive values instead of caching flags where possible.
- **Boilerplate is fine.** Explicit, repetitive, readable code beats a clever abstraction. Do not build a generic layer to save a few lines.
- **One implementation per helper.** Never implement the same helper in more than one place. Before writing one, search for it; if it exists, use it or move it to a shared home. (Boilerplate that repeats a *shape* is fine; a second copy of the same *tool* is not.)
- **Documented, concisely.** Each file opens with a one- or two-line statement of what it is for. Each exported symbol gets a short comment when its name does not already say it. Comment the why, never narrate the what. One good sentence is enough.
- **Maintainable by agents and humans.** Small files with one job, predictable names mirroring Three.js where a counterpart exists, no hidden globals, no action at a distance, dependencies passed explicitly. A reader should understand a file without opening five others.

## Verification

- CI: our own unit tests + pixel-diff against Three.js.
- **No CI test may depend on the performance of the machine** (owner's rule). A CI check passes or fails on correctness only: never assert on elapsed time, frame rate, throughput ("at least N iterations in T seconds"), memory-size thresholds that vary by machine, or how many times a race was observed in a fixed time window. Drive tests by a fixed amount of work (N iterations, N frames, N commits), use fake clocks instead of real timers, and wait on explicit conditions instead of sleeps. Timeouts are allowed only as generous safety nets against hangs, declared in one place, never as the thing being tested. Anything that measures speed belongs in `bench/` and runs manually.
- Before a release (manual, not CI): interoperability runs against real ecosystem projects, and the benchmark suite vs Three.js.

## Commands

All scripts are bash, run from anywhere, and need no sudo. Toolchain pins live at the top of each script.

- `tools/install-toolchain.sh`: installs pinned Odin (dev-2026-11a, LLVM 20.1.8), `wasm-ld` (lld 20.1.8) and `wasm-opt` (binaryen version_133) into `tools/toolchain/` (idempotent, checksum-verified).
- `. tools/env.sh`: puts that toolchain on PATH (the other scripts source it).
- `tools/fetch-ref.sh`: fetches `three` r187 and `wamr3d` at a pinned commit into `ref/` (read-only reference; never execute anything from it).
- `tools/build.sh [--release]`: the one build command. Fails first if the generated ABI is stale (`pnpm layout --check`), then builds `platform/web` into `dist/locus3d.wasm` (shared memory) and `dist/locus3d-single.wasm` (non-shared, main-single mode), generates `js/src/runtime/generated/{build,wgpu-interface}.js` (gitignored; needed by Vite, the harness and the package), then runs `pnpm build:js`. `--release` uses `-o:speed` plus `wasm-opt -O3`. Run it before any browser test.
- `node tools/smoke-wasm.mjs`: instantiates both engine variants in node and checks `engine_init` and `locus_version`.
- `tools/test-odin.sh`: `odin test` for every package under `tests/odin/` (Odin unit tests live there, not next to engine code).

- `pnpm install`, then `pnpm exec playwright install chromium` once.
- `pnpm test` (Vitest), `pnpm typecheck`, `pnpm build:js` (facade package into `js/dist/`).
- `pnpm test:visual [scene ...]`: pixel-diff every scene in `tests/visual/scenes.ts` (or the named ones), Three.js vs locus3d; report in `tests/visual/out/`. Each scene declares its page `isolation` and `expected` (`pass`, or `pending` = locus3d lacks the features yet: a failure prints PENDING and does not fail the run, a pass fails it until flipped to `pass`; CI runs plain `pnpm test:visual`) (served with or without COOP/COEP) and the `locusMode` locus3d must end up in. `pnpm test:visual:selfcheck` diffs Three.js against itself to check the harness. Phase 0 exit: `pnpm test:visual triangle-basic triangle-basic-fallback` (the cube scenes need Phase 1/2 features).
- `pnpm test:runtime [name ...]`: browser runtime tests in `tests/runtime/` (S6 tearing test with two negative controls, engine boot in both modes incl. the query instance, init rejection without WebGPU, the randomized scene-graph test against three with engine world-matrix checks, the memory test). `--ms=N` sets the tearing-test duration.
- `pnpm bench [--objects=N --frames=N --libs=a,b --writes=x,set,add --label=name]`: release build, then the S4 browser benchmark (100k meshes whose positions all change every frame; locus3d worker/main-single vs three WebGPU/WebGL on the real GPU, `gpu` profile). Prints a table, writes `bench/results/s4-*.{json,md}`. `pnpm bench:s9`: f64-vs-f32 read-back evidence into `bench/results/s9-precision.md`.
- `pnpm layout`: regenerate `core/abi/abi.odin` and `js/src/abi/abi.ts` from `tools/layout/schema.ts`; `pnpm layout --check` fails if they are stale. Never edit the generated files.
- `pnpm compat`: regenerate `COMPAT.md` (sections for `three`, `three/webgpu`, `three/tsl`) from `tests/compat/status.json` (edit the status file, never `COMPAT.md`; non-main entries prefix keys, e.g. `webgpu:WebGPURenderer`).
- `pnpm test:crossbrowser [browser ...] [--checks=prefix,...]`: manual pre-release run of capability probe, spikes S1/S2, runtime tests and visual scenes in Firefox, Zen and Safari (geckodriver started by the runner; Safari via the owner's already-running `safaridriver -p 4795`, reached over ssh; see `tests/crossbrowser/README.md`, results in `RESULTS.md`).
- Headless Chromium launch flags (WebGPU + WebGL2) are declared once in `tests/visual/config.ts`; reuse them, do not restate them.
- `spikes/<name>/`: throwaway Phase 0 experiments, each self-contained with its own README and result. Not production code.
