# locus3d roadmap

Drop-in Three.js replacement: Odin engine, WASM, off-main-thread. Baseline: three **0.187.0 (r187)**. Decisions and rules are in `AGENTS.md`.

Phases are ordered by dependency. A phase is done when its exit criteria hold, its unit tests pass, and its visual scenes match Three.js within tolerance.

## Status (2026-11-18)

- **Current phase: closing Phase 1, then Phase 2.** Pushed to `xuckless/locus3d` (private). Phase 0 is complete except the Safari run (blocked on the Mac: Safari never accepts an automation session) and a first real CI run (queued on first push; never run before).
- **Phase 1 still open**: material-record leak in main-single mode (`pnpm test:runtime` `memory:main-single` fails); worker lifecycle, `renderer.dispose()` and device-loss handling; engine wasm shipped as package assets instead of inlined base64; the 1M-node scene-graph check; a clean write-path benchmark after the `Mesh` fast-properties fix.
- **Done ahead of their phases** (facade level, differential-tested against `three@0.187.0`): materials, textures, lights and shadows, cameras, built-in geometries, objects and `Raycaster`, loaders incl. `ObjectLoader`, animation runtime, audio, helpers, GLSL `ShaderChunk`/`ShaderLib`/`UniformsLib`.
- **What renders today**: untextured `MeshBasicMaterial` meshes, pixel-identical to three through both `WebGLRenderer` and `WebGPURenderer` names (perspective/orthographic, depth, blending, sides, alpha test, vertex colours, fog, multi-material, MSAA, three's sorting and culling), in both run modes. Not yet: textures, lights and lit materials, shadows, lines/points/sprites, instancing/skinning, tone mapping.
- **Numbers**: `pnpm test` 7,725 tests; `pnpm test:visual` 54 pass, 2 pending; `pnpm test:runtime` 14 pass, 1 fail; `COMPAT.md` main `three` entry 342 of 443 exports `done`, 54 `facade`, 41 `partial`, 6 `missing`.
- **Decided 2026-11-18**: the WebGL2 backend moves up to the start of Phase 2 (see "Next up" there). **Waiting on the owner**: Safari automation on the Mac (Safari never accepts an automation session).

## Standing rule: no machine-dependent CI tests

Owner's rule from 2026-11-18; full text in `AGENTS.md` under Verification. CI checks pass or fail on correctness only, never on elapsed time, throughput, frame rate or how often a race shows up in a time window. Speed measurements live in `bench/` and run manually.

- [ ] Existing violation to fix: `pnpm test:runtime` `frame-commit:*` runs for a fixed wall-clock duration and requires a minimum number of observed commits (`MIN_PROTOCOL_OBSERVATIONS` in `tests/runtime/verdicts.ts`), and its two negative controls must observe tearing within that window. Drive all three by a fixed number of commits, and make the negative controls deterministic (force the interleaving instead of waiting for it)
- [ ] Audit the rest of `tests/runtime/` and `tests/visual/` for the same pattern (for example memory checks compared against fixed megabyte thresholds) and convert or move them to `bench/`

## Build-out mode (temporary rule, Phase 2 to the end of the feature phases)

Owner's rule from 2026-11-18; full text in `AGENTS.md`. From Phase 2 onward this is a rapid, sprint-heavy build-out: copy it, improve it, build it all the way first.

- Build breadth first; do not stop to optimise or polish what already works to spec.
- Correctness stays the gate: each feature is up to spec, tested against three (differential tests, pixel-diff scenes), reviewed enough to work properly, and follows the code ruleset.
- No extensive benchmarking, stability loops or load tests during build-out. Record suspected performance problems under Phase 8 and keep building.
- Extensive benchmarking and the fix/improve pass that makes everything better than three.js happen at the very end (Phase 8). Remove this section then.

---

## Phase 0: Foundations and risk spikes

The architecture rests on a few things that have not been proven with Odin. Prove them before building on them. If a spike fails, stop and revisit the design with the owner.

### Setup
- [x] `git init`, MIT `LICENSE`, `THIRD_PARTY_NOTICES.md` (three.js, wamr3d), `.gitignore`
- [x] Install Odin (not currently on this machine) and pin the compiler version; install `wasm-opt` (binaryen)
- [x] Script to fetch pinned `three@0.187.0` and `aymen94/wamr3d` (pinned commit) into `ref/`
- [x] Repo skeleton: `core/`, `platform/web/`, `js/`, `tests/`, `bench/`, `tools/`
- [x] JS workspace: pnpm, TypeScript, Vite, Vitest, Playwright
- [x] One build command producing `locus3d.wasm` + JS bundle; record commands in `AGENTS.md` (`tools/build.sh [--release]`)
- [ ] Read wamr3d's `ARCHITECTURE.md`, `PERFORMANCE.md`, `STATUS.md`; note what to reuse and what to avoid

### Spikes (each ends with a short written result in the PR description)
- [x] **S1 Odin + WebGPU in a Worker**: `js_wasm32` build using `vendor:wgpu`, drawing a triangle to an OffscreenCanvas from a Worker. Passes in headless Chromium on the real GPU (`spikes/s1-wgpu-worker/`).
- [ ] S1 follow-up: check Firefox and Safari. `pnpm test:crossbrowser` (`tests/crossbrowser/`, results 2026-11-17 in `RESULTS.md`): **Firefox 160 and Zen 1.21.16b (Gecko 154) pass everything** (S1, S2/S3/S5, runtime tests, `triangle-basic` in both modes) but only with `dom.webgpu.enabled=true`; with default prefs on Linux there is no `navigator.gpu`. **Safari not tested yet**: the runner now attaches to the owner's `safaridriver -p 4795` (2026-11-17), but Safari answers every new-session request with "timed out while connecting to a Safari instance" (see `RESULTS.md`).
  - [ ] Safari: owner checks Safari > Develop > Developer Settings > "Allow Remote Automation" (and any prompt in their GUI session) with `safaridriver -p 4795` running; then `pnpm test:crossbrowser safari` (hazard controls last) and record the column in `RESULTS.md`. Runner support for the attached driver is done; the device-pixel screenshot scaling path is unverified on real Safari output.
  - [ ] Firefox/Linux has no WebGPU by default (Firefox 160 and Zen 1.21.16b): until it ships, those users get `init()` rejecting with "WebGPU is not available". Needs the WebGL2 backend behind the RHI (Phase later) or a clear error path; three's own `WebGPURenderer` falls back to WebGL2 there, so the drop-in claim needs it.
  - [x] Runtime error messages: `tests/runtime/page/main.ts` now reports `${e.name}: ${e.message}\n${e.stack}`, so Firefox failures show the message.
  - [x] Verdict conditions of the runtime tests are one module, `tests/runtime/verdicts.ts`, used by `tests/runtime/run.ts` and `tests/crossbrowser/evaluate.ts` (rows that only exist in `run.ts` still carry their own inline conditions; move them into the module when they need a cross-browser verdict).
- [x] S1 follow-up: visual harness must capture WebGPU canvases under the `swiftshader` CI profile (Playwright screenshots come back blank there)
- [x] **S2 Shared memory**: Odin WASM built with imported shared memory (atomics + bulk-memory), instantiated in a Worker with a `WebAssembly.Memory({shared:true})` created on main.
- [x] **S3 Two instances, one memory** (works under the multi-instance rules in `AGENTS.md`; stock Odin runtime does not tolerate it unaided): the same module instantiated on main and in the Worker over that memory, each with its own stack and globals. Main calls a read-only function while the Worker runs. This is the WASM threads model; confirm Odin's runtime and allocators tolerate it.
- [x] **S4 Facade write path**: a JS `Object3D`-like facade writing position into shared memory with a dirty bit; Worker renders 100k moving cubes. Measure main-thread cost per write vs Three.js. `pnpm bench` (`bench/`, real GPU): 100k meshes, every position written every frame, worker renders all of them as instanced triangles. Main thread per frame (medians, f64): locus3d worker 2.5-2.7 ms (writes 1.0-1.2 + commit 1.4-1.5), three WebGLRenderer 50-58 ms (writes 2.1-2.6 + render 47-56), three WebGPURenderer 330-341 ms; locus3d main-single 7.0-7.1 ms. Engine thread 2.7-2.8 ms CPU per frame, 60/60 commits rendered. JS heap 14 MB vs 129 MB (WebGL) / 393 MB (WebGPU); browser PSS +136-148 MB vs +240-258 MB / +1051-1061 MB. Results: `bench/results/s4-real-f64-*`. Fixed on the way: per-write dirty marking through three calls (now one inlined `DirtySet.mark`), per-record copies (now coalesced runs, JS and Odin), and V8's ~8x slower `copyWithin` on misaligned SharedArrayBuffer ranges (`State` is `#align(64)`).
- [x] **S5 Memory growth**: decide between reserving a large maximum up front or stable chunked pools, so typed-array views held by facades are never invalidated.
- [x] **S6 Frame commit**: snapshot/double-buffer protocol with `Atomics.wait/notify`; prove no tearing while main mutates during a worker frame. Protocol in `js/src/runtime/frame-protocol.ts` (ownership handoff by CAS, no seqlock reads); `pnpm test:runtime`: ~25k commits of 4096 coherently mutated objects, 0 mixed frames, both negative controls (live reads, protocol bypass) tear.
- [x] **S7 Fallback mode**: the same build running single-instance on the main thread without cross-origin isolation. Design amended: same code, second link variant (`locus3d-single.wasm`, non-shared memory import), because a memory import's shared flag must match and Firefox/Safari refuse shared memory without isolation. Renders pixels identical to worker-shared and Three.js (`triangle-basic-fallback`).
- [x] **S8 GLSL to WGSL**: evaluate translator candidates as a lazy WASM chunk (naga compiled to WASM is the first candidate) against Three's assembled `MeshStandardMaterial` GLSL. Record size and coverage.
- [x] **S9 Numeric precision**: Three stores transforms as JS doubles. Decide f64 vs f32 for facade-visible fields so read-back (`mesh.position.x`) matches Three. Decided: f64 (`Real` in `tools/layout/schema.ts`) for position/quaternion/scale/matrix/matrixWorld in every State copy; the engine derives f32 GPU instance data camera-relative (`core/drawlist`). Evidence: f32 storage changes 11 of 11 observable Three behaviours (read-back of 0.1, `===`/`equals`, JSON, 1-min accumulated animation, an object at x = 1e5 that cannot move by 0.001/frame, quaternion/matrix equality, decompose), f64 changes none (`bench/results/s9-precision.md`). Cost at 100k all-dirty objects (worker mode, x writes): f64 2.5 ms main/frame vs f32 1.95 ms (writes 1.04 vs 0.90, commit 1.44 vs 1.05), engine apply 1.1 vs 0.7 ms; Object_Record 96 vs 56 B, State 12.6 vs 7.3 MB per copy (4 copies), browser PSS +136-148 vs +113-128 MB (`bench/results/s4-real-f{64,32}-*`).

### Tooling
- [x] Layout generator: one schema emits Odin structs and TS offset constants for all shared-memory records. The runtime's records, commit buffers, channel, id space, capacities and shared enums all come from it (nested records, arrays of records, constant-named lengths, scalar aliases, declared alignment); `tools/build.sh` fails on a stale generated file; `abi_*` exports are addresses only.
- [x] Visual harness: Playwright renders the same scene module in Three.js and locus3d, diffs screenshots with a tolerance, writes a report
- [x] Odin unit test runner and Vitest wired into CI together with the visual harness (`.github/workflows/ci.yml`; written but never executed: the repo has no remote yet, so the first real run may need fixes)
- [x] `COMPAT.md`: generated table of every export in `three` r187 with status (missing / partial / facade / done), one section per entry point (`three`, `three/webgpu`, `three/tsl`)
- [x] `COMPAT.md` status split: `facade` (class matches Three and is differential-tested, the engine does not consume it yet) is separate from `done` (complete end to end); legend generated into `COMPAT.md` from `tests/compat/generate.ts`. Reclassify entries from `facade` to `done` as the renderer starts consuming them.
- [x] Flaky unit tests: loader scenarios run on a fake clock (`runOnFakeClock` in `tests/math/fake-dom.ts`), differential and runtime-unit files share one declared 120 s timeout (`vitest.config.ts`, project `differential`) instead of per-test numbers, Source chains reduced to 60; duplicated differential helpers have one home each
- [ ] Visual harness robustness: `tests/visual/run.ts` now has explicit timeouts and a bounded retry (3 attempts) of infrastructure errors only, reported per scene; typechecked but not yet run 3 times in full (`pnpm test:visual` x3 still to do)
- [x] `README.md` (house style, SVGs under `docs/readme/`); revisit its numbers and the "Where it stands" section whenever the status changes
- [ ] `.github/workflows/ci.yml` passes `actionlint` but has never run on a real runner: expect fixes on the first run
- [ ] Bench harness for pre-release runs. Done: `pnpm bench` (100k-object write path vs Three.js: main-thread time, worker CPU time, JS heap, process memory; results in `bench/results/`) and `pnpm bench:s9`. Remaining: GPU frame time, load time, bundle size, and the Phase 8 scenario list

- [ ] Report upstream to Odin: package-level `@(thread_local)` is a plain global on wasm; default wasm allocator unlock can spin forever
- [ ] Seqlock/snapshot reads need an explicit acquire fence before the second read (S6). The S6 commit path avoids seqlock reads (buffer ownership moves by CAS); still applies to the future worker-to-main snapshot that queries will read.
- [ ] Guard region below the main instance's static stack so overflow traps instead of corrupting data

**Exit**: spikes S1 to S7 pass, or the design has been amended; a triangle is rendered by the real pipeline (facade → shared memory → commit → worker → WebGPU) and pixel-diffed in CI.

Exit status (2026-11-17): **not met yet.** The triangle part holds: `triangle-basic` (worker-shared) and `triangle-basic-fallback` (main-single) render through facade → shared memory → commit → engine → WebGPU and match Three.js byte-for-byte locally (`pnpm test:visual triangle-basic triangle-basic-fallback`). S4 and S9 are closed (`pnpm bench`, `pnpm bench:s9`; numbers above). Firefox and Zen pass with `dom.webgpu.enabled=true` (`tests/crossbrowser/RESULTS.md`). Open: the Safari run (in progress), and CI (workflow written but never run, see Tooling). Phase 1 proceeds in parallel; neither open item blocks it.

---

## Phase 1: Core runtime

- [x] Engine memory: pools of 4096-slot chunks grown by the engine instance at stable addresses, generational handles (node record generation, parent generation in links), slot free-lists (`js/src/runtime/pools.ts`, `core/scene/pools.odin`)
- [x] Facade base: slot allocation, view binding, dirty sets and bits, `FinalizationRegistry` slot release (`js/src/core/object-binding.ts`, `transform-storage.ts`)
- [x] Math in TS (pure JS, translated from Three). Done: all of `src/math` that `three` exports: `Vector2/3/4`, `Matrix2/3/4`, `Quaternion`, `Euler`, `Color`, `ColorManagement`, `MathUtils`, `Box2/3`, `Sphere`, `Plane`, `Ray`, `Line3`, `Triangle`, `Frustum`, `FrustumArray`, `Spherical`, `Cylindrical`, `SphericalHarmonics3`, `Interpolant` and its five subclasses, constants. Out-of-scope arguments (Object3D, cameras, buffer attributes) use structural types in `MathInterfaces.ts`
- [x] Memory-backed variants for object-owned fields: `position`, `scale` (Vector3), `quaternion` (Quaternion) over engine memory with Euler sync as in three; `matrix`/`matrixWorld` are plain-array Matrix4 with an access hook (deferred world matrices; only matrices main changed are committed). `up` and `rotation` stay plain (not engine data)
- [ ] S4 follow-ups at scale. Done: pools replace the static State copies (12-object scene: 16 MB engine memory, was 80 MB), the commit copies per-group records (24 B per moved object instead of 96 B), render() is 0.8 ms at 100k all-dirty. Remaining: position writes cost 4.1 ms per 100k (own accessors for exact own keys; a prototype-accessor variant measured 2.7 ms); the draw list still walks every slot and each mesh's chain every frame and re-uploads all instances; engine apply+render is ~6 ms CPU per 100k-dirty frame (world matrices now included)
- [ ] Math in Odin (same semantics) for engine and query use
- [ ] `EventDispatcher`, `Layers`, `Clock`/`Timer`, UUID generation. Done (pure TS in `js/src/core/`, translated from Three, differential-tested against `three@0.187.0` in `tests/math/core.test.ts`): `EventDispatcher`, `Layers`, `Clock`, `Timer` (UUID generation is `MathUtils.generateUUID`). Remaining: `Object3D` must extend `EventDispatcher` and own `layers` (tracked in the `Object3D` item); `Layers` stays pure JS (a single `mask` number), so engine-side layer tests read it per object at commit.
- [x] `Object3D`: the full r187 API (every prototype member, flags, pivot, events, toJSON, clone/copy, subclassing), differential-tested in `tests/math/object3d.test.ts`, three's unit tests ported, randomized scene-graph tests detached and engine-bound
- [x] Object3D transform write path (node, bound `Object3D`: 1.67 ms vs three 2.60 ms per 100k `position.x` writes): every transform write is one store plus two unconditional dirty-byte stores (`js/src/runtime/dirty.ts`; was a per-record dirty list, ~3 ms of 4.1 ms per 100k writes), commits scan flagged 64-record blocks only (idle `render()` ~0.01 ms at 100k, 0.03 ms at 1M in `pnpm bench:write`); one detached storage array per object, slot-only FinalizationRegistry entries. Benchmarks: `pnpm bench` now reports idle `render()` and heap per object; `pnpm bench:write` (node, no GPU) runs 1M objects. Results `bench/results/s4-write-path-*`
- [x] `Mesh` (and `BufferGeometry`, `drawRange`, `BufferAttribute`/`InterleavedBuffer`, `MeshPhysicalMaterial`) in V8 fast mode with one map per class: shared accessors, state in NodeState / symbol-keyed fields (`core/render-tracking.ts`, `geometry-binding.ts`); `tools/check-fast-properties.ts` (`pnpm check:shapes`, run by `pnpm test`) checks 203 classes. Node: detached Mesh 1399 B vs three 1835 B. Browser bench not re-run yet (2026-11-18)
- [ ] Object3D per-object heap below three's by a wide margin: still ~15 heap objects per object as in three (Euler + its two change closures, `up`, `layers`, `userData`, `animations`, uuid string, NodeState, binding); `Mesh.writeKindFields` is a closure per mesh (Mesh.ts, owned by the geometry/material work)
- [x] `Scene`, `Group`
- [x] World-matrix update in Odin over dirty subtrees (`core/scene/graph.odin`), bit-identical to three; main computes three's values lazily on access (`js/src/core/world-matrix.ts`)
- [x] `BufferAttribute` family (all typed variants incl. `Float16`/`Uint8Clamped`, `InterleavedBuffer`, `InterleavedBufferAttribute`, `InstancedBufferAttribute`, `InstancedInterleavedBuffer`, `GLBufferAttribute`), `needsUpdate`, update ranges: full r187 facade, three's unit tests ported, differential-tested (`tests/math/geometry.test.ts`); arrays stay in JS and reach the GPU through staged uploads (DESIGN in `js/src/core/geometry-binding.ts`). Drawing of non-position attributes, instancing and `GLBufferAttribute` is tracked on the renderer lines
- [ ] `BufferGeometry`. Facade done (full r187 API incl. morph attributes, bounds, `computeVertexNormals`/`computeTangents`, transforms, `toNonIndexed`, `toJSON` (also inside `Mesh.toJSON`), `dispose`; `InstancedBufferGeometry`), differential-tested. Engine: index (Uint16/Uint32), `drawRange`, `groups` with material arrays (one draw per group), `position`, `color` (float and normalized), vertex views for `uv`/`normal`, bounding sphere for culling, updates after first render and dispose/recycling draw as three. Remaining: Uint8 indices, non-Float32 positions, morph attributes, instancing, `indirect`, wireframe ranges; see deviations 18-24
- [ ] Worker bootstrap, lifecycle, error propagation to main, context loss/device lost handling
- [x] Phase 0 slice gaps: `material.color` and other material fields changed after first render, perspective cameras, depth testing (Phase 2 renderer core; visual scenes `perspective-depth`, `swap`, ...)
- [ ] Slot recycling and `dispose()`. Done: object, attribute slots; material/geometry records refcounted by node records (`objects/mesh-binding.ts`) and freed on dispose()/collection once unnamed; material-array Lists freed when the mesh is collected. Remaining: `pnpm test:runtime memory:main-single` FAILS (8001 material records not freed after churn; worker-shared passes), cause not found yet; pool exhaustion within one engine wake still throws
- [ ] Facades rendered by more than one renderer (Phase 0 throws: one engine memory per facade)
- [x] In worker-shared mode `domElement.width/height` stay at their pre-transfer values after `setSize`: mirrored as own accessors (`Renderer.ts`, deviation 35; `pnpm test:runtime renderer:worker-shared`)
- [ ] Package: Vite lib mode inlines both engine wasm variants as base64; ship them as assets with streaming compile
- [x] Renderer shell: `WebGLRenderer` and `WebGPURenderer` both map to our renderer (`js/src/renderers/Renderer.ts`); `domElement`, `setSize`, `setPixelRatio`, `setAnimationLoop`, `setClearColor`, `info`, `dispose`, async `init()`

**Exit**: Three's math/core behaviors covered by our unit tests; scene graph of 1M nodes updates within budget; `COMPAT.md` core rows done.

---

## Phase 2: Renderer core (Tier 1)

### Next up: WebGL2 backend (was Phase 6; moved up by the owner on 2026-11-18)

Firefox and Zen on Linux have no WebGPU by default, and Three's `WebGPURenderer` falls back to WebGL2 there, so the drop-in claim needs it. Built now, directly after renderer core step 1 (untextured `MeshBasicMaterial`), so that everything after it in this phase (textures, lights, lit materials, shadows) lands on both backends from the start.

- [ ] RHI WebGL2 implementation, selected automatically when WebGPU is unavailable
- [ ] Shader path for GLSL ES 3.0: built-ins from Three's GLSL chunks; user GLSL passes through untranslated
- [ ] Worker OffscreenCanvas WebGL2 path and main-thread fallback
- [ ] Feature gaps vs WebGPU documented; visual suite runs on both backends
- [ ] Real `WebGL2RenderingContext` from `getContext()` on this backend

- [ ] From here on, every renderer feature lands on both backends, and each visual scene declares the backends it runs on (both by default)

**Exit for this block**: full visual suite passes on WebGL2 in Chrome, Firefox, Safari.

### Renderer features

- [ ] RHI (`core/rhi`): devices, buffers, textures, samplers, bind groups, pipelines, render passes. WebGPU implementation. Done: buffers, render-attachment textures (MSAA, RGBA16F, depth/stencil formats), bind groups with dynamic offsets, declarative pipeline descriptions (blend, depth/stencil, cull, override constants), render passes. Remaining: sampled textures and samplers (with textures)
- [x] GLSL library exports `ShaderChunk`, `ShaderLib`, `UniformsLib`: string-identical to the npm `three` build (generated by `tools/port-glsl.ts`, which applies Three's build-time GLSL transform; `tests/math/shaders.test.ts`). These serve user code and the Phase 5 custom-GLSL path; built-in rendering uses the WGSL library below
- [ ] Shader system: WGSL chunk library translated from Three's `ShaderChunk`/`ShaderLib` (wamr3d WGSL as reference), define/variant permutations, pipeline cache keyed by material + geometry + pass state. Done (`core/render/shaderlib/`, `core/render/pipelines.odin`): chunks (colorspace, fog, alpha test, output), `meshbasic` complete without textures, declared variant keys as WGSL override constants, pipeline cache keyed by (variant, raster state, formats, samples), bind groups per frame/material/object with room for textures and lights. Remaining: every other ShaderLib program, textures, lights
- [x] Render list: frustum culling, opaque/transmissive/transparent sorting, `renderOrder`, layers, groups/multi-material (`core/drawlist`, both facades' sorts; Odin `tests/odin/engine/drawlist_test.odin`, runtime `renderer:*`, visual scenes)
- [ ] Draw submission: state dedup, bind group reuse, per-object uniform ring buffers. Done: one storage buffer of per-draw model-view matrices per frame, consecutive identical draws merged into instanced draws, pipeline and bind group changes only on change. Remaining: per-object uniforms beyond model-view (normal matrix with lights), larger-batch merging across materials
- [ ] Cameras. Facade level done (pure TS on our `Object3D`, `js/src/cameras/`, differential-tested in `tests/math/cameras.test.ts` and, inside deferred-render scenes, `tests/math/cameras-render.test.ts`): `Camera` (`matrixWorldInverse` kept equal to three's across deferred renders, by its update hook, `core/update-hooks.ts`), `PerspectiveCamera`, `OrthographicCamera`, `ArrayCamera`, `StereoCamera`, `toJSON`/`copy`/`clone`. Engine: any camera through `projectionMatrix`/`matrixWorldInverse` (perspective, ortho, view offset, zoom), both coordinate systems and `reversedDepthBuffer` (three/webgpu forces `WebGPUCoordinateSystem` as it does). Remaining: `ArrayCamera` multi-viewport rendering (throws), `StereoCamera` rendering; `CubeCamera` is not ported (needs a renderer and render targets)
- [ ] Objects: `Mesh`, `Line`, `LineSegments`, `LineLoop`, `Points`, `Sprite`. Facade level done for `Line`, `LineSegments`, `LineLoop` (`computeLineDistances`, `updateMorphTargets`, `raycast` with threshold/draw range/index, `intersectsFrustum`), `Points` and `Sprite` (`center`, `raycast` for perspective/orthographic cameras, `toJSON`), `Bone`, `ClippingGroup` (`webgpu` entry): pure TS on `Object3D`/`BufferGeometry`, three's unit tests ported next to the sources, differential-tested in `tests/math/objects.test.ts` (random geometries, transforms, rays, thresholds, layers). Remaining, engine side: draw `Line*` (line pipeline, `lineDistance`, dashes), `Points` (point sprites, `sizeAttenuation`), `Sprite` (billboard quad, `center`, `rotation`), and `ClippingGroup` clipping; `Mesh` is tracked on its own lines
- [ ] `Material` base. Facade level done (pure TS in `js/src/materials/`, differential-tested in `tests/math/materials.test.ts`). Engine (`js/src/renderers/material-binding.ts`, `core/render/state.odin`): blending (all modes, custom factors/equations, blend color, premultipliedAlpha), depth test/write/func (reversed), stencil, `side` incl. two-pass transparent DoubleSide and `forceSinglePass`, `transparent`/`opacity`, `alphaTest`, `alphaToCoverage` with MSAA, `colorWrite`, `polygonOffset`, `visible`, `allowOverride`, `version`/`needsUpdate` semantics. Remaining: clipping planes, `alphaHash`, `dithering`, `toneMapped` (with tone mapping), `dispose` freeing the record (records are released on collection)
- [ ] Materials. Facade level done for `MeshBasicMaterial`, `MeshLambertMaterial`, `MeshPhongMaterial`, `MeshStandardMaterial`, `MeshNormalMaterial`, `MeshDepthMaterial`, `MeshDistanceMaterial`, `MeshMatcapMaterial`, `MeshToonMaterial`, `LineBasicMaterial`, `LineDashedMaterial`, `PointsMaterial`, `SpriteMaterial`, `ShadowMaterial` (plus `MeshPhysicalMaterial`, `ShaderMaterial`, `RawShaderMaterial`, see their lines). Rendering: `MeshBasicMaterial` complete except texture maps (color, opacity, vertexColors, fog, alphaTest, all render state; pixel-identical scenes in `tests/visual/scenes/`). Remaining, engine side: WGSL pipelines for every other class, texture maps, wireframe (drawn filled), `flatShading`, env maps
- [ ] Lights. Facade level done (`js/src/lights/`, differential-tested in `tests/math/lights.test.ts`): `Light`, `AmbientLight`, `DirectionalLight` (+ `target`), `PointLight`, `SpotLight` (+ `map`, `target`), `HemisphereLight`, `RectAreaLight`, `LightProbe`, with `power`, `copy`/`clone`/`dispose`/`toJSON`. Remaining, engine side: collect the lights of a scene into the draw state and light every built-in material (LTC for `RectAreaLight`, spherical harmonics for `LightProbe`, spot `map`)
- [ ] Shadows. Facade level done (`LightShadow`, `DirectionalLightShadow`, `SpotLightShadow`, `PointLightShadow`: shadow camera, `updateMatrices`, `getFrustum`, viewports, `getFrameExtents`, `copy`/`clone`/`toJSON`, `dispose` releasing `map`/`mapPass`). Remaining, engine side: create and render the shadow maps (`map`, `mapPass`, `mapType`), all `ShadowMap` types, sampling with `matrix`, bias/normalBias/radius/`blurSamples`, `autoUpdate`/`needsUpdate`
- [ ] Textures. Facade level done (pure TS in `js/src/textures/`, differential-tested in `tests/math/textures.test.ts` with DOM fakes): `Texture`, `TextureSource`/`Source`, `DataTexture`, `Data3DTexture`, `DataArrayTexture`, `CanvasTexture`, `VideoTexture`, `VideoFrameTexture`, `HTMLTexture`, `CubeTexture`, `CubeDepthTexture`, `DepthTexture`, `CompressedTexture`, `CompressedArrayTexture`, `CompressedCubeTexture`, `FramebufferTexture`, `ExternalTexture`: ids, uuids, `version`/`needsUpdate`/`needsPMREMUpdate` counters, `onUpdate`, `dispose` events, `toJSON(meta)`, `clone`/`copy`, `updateMatrix`/`transformUv`, `setValues`. Remaining, engine side: read those fields and counters to create, upload and re-upload GPU textures (all formats and types, `updateRanges`, `layerUpdates`, `mipmaps`, `mipmapsAutoUpdate`, `generateMipmaps`, `flipY`, `premultiplyAlpha`, `unpackAlignment`, `colorSpace`, `anisotropy`, wrap/filter, `channel`, `matrix` uv transforms), sampler state, `dispose` -> free
- [ ] Image sources crossing to the worker (ImageBitmap transfer, video frames)
- [ ] Color management, output color space, tone mapping (all Three operators), exposure. Done: sRGB and linear-sRGB output for both facades (WebGL in-shader encoding; three/webgpu RGBA16F frame buffer and RenderOutputNode pass), clear/fog colors in the right space. Remaining: tone mapping operators and exposure (warned), other output color spaces
- [ ] `Fog`, `FogExp2`, scene background (color/texture/cube/equirect), `backgroundBlurriness/Intensity/Rotation`. Done: `Fog`/`FogExp2` in MeshBasicMaterial (both facades), `scene.background` as a `Color`. Remaining: background textures/cube/equirect and their parameters, fog in the other materials
- [ ] Environment maps and PMREM (`PMREMGenerator`), `scene.environment`, IBL
- [x] Built-in geometries (all 21 classes of `three/src/geometries`: `Box`, `Capsule`, `Circle`, `Cone`, `Cylinder`, `Dodecahedron`, `Edges`, `Extrude`, `Icosahedron`, `Lathe`, `Octahedron`, `Plane`, `Polyhedron`, `Ring`, `Shape`, `Sphere`, `Tetrahedron`, `Torus`, `TorusKnot`, `Tube`, `Wireframe`). Generated in TypeScript exactly as three does (`js/src/geometries/`), not in Odin: attribute arrays are user-visible JS typed arrays (`geometry.attributes.position.array`) and must be bit-identical to three's (same typed-array classes, index type by vertex count, groups, `parameters` key order). Three's unit tests ported; differential-tested in `tests/math/geometries.test.ts` (default and randomized parameters, edge cases, shapes with holes, extrusion along paths, thresholds, `toJSON`/`fromJSON`, `copy`/`clone`, bounds). They draw through the existing indexed/non-indexed geometry path; group-per-material drawing stays on the `BufferGeometry` line
- [x] MSAA, `setViewport`/`setScissor`, `autoClear` flags, `clear*` (clears apply with the next render, one drawing buffer per frame: deviations 26-27)
- [ ] Callbacks: `onBeforeRender`/`onAfterRender`/`onBeforeShadow` run on main around the commit. Done for `onBeforeRender`/`onAfterRender` of objects and scenes (three's arguments, compared with three in `renderer:*` runtime tests; deviation 28). Remaining: `onBeforeShadow`/`onAfterShadow` (with shadows), `Material.onBeforeRender`
- [ ] Renderer core gaps (Phase 2 step 1 leftovers): several `render()` calls per frame keep only the last (split screens, overlays with `autoClear = false`; deviation 26), `setOpaqueSort`/`setTransparentSort`, `ArrayCamera`, `scene.background` textures, wireframe, dithering; a mesh's material-array list (pool `List`) is not released when the mesh itself is collected (only when it switches back to a single material)
- [ ] Helpers. Facade level done (`js/src/helpers/`: `ArrowHelper`, `AxesHelper`, `Box3Helper`, `BoxHelper`, `CameraHelper`, `DirectionalLightHelper`, `GridHelper`, `HemisphereLightHelper`, `PlaneHelper`, `PointLightHelper`, `PolarGridHelper`, `SkeletonHelper`, `SpotLightHelper`; three's unit tests ported, differential-tested in `tests/math/helpers.test.ts` over target changes, `update()`, `setColors`, `copy`/`clone`/`dispose` and world-matrix updates). Deferred renders run the `updateMatrixWorld` override bodies of `Box3Helper`, `PlaneHelper`, `SkeletonHelper` as update hooks (`core/update-hooks.ts`). Remaining: engine drawing of `Line*` and wireframe meshes

**Exit**: static lit PBR scenes with shadows and environment lighting pixel-match Three.js.

---

## Phase 3: Assets and native loaders (Tier 1)

- [ ] Loader base: facade level done, a faithful pure-JS port of three r187 `src/loaders` (`js/src/loaders/`, `js/src/audio/AudioContext.ts`): `LoadingManager`/`DefaultLoadingManager`, `Loader`, `Cache`, `LoaderUtils`, `FileLoader` (streamed progress, in-flight de-duplication, `HttpError`), `ImageLoader`, `ImageBitmapLoader`, `TextureLoader`, `CubeTextureLoader`, `DataTextureLoader`, `CompressedTextureLoader`, `AnimationLoader`, `AudioLoader`, `AudioContext`; differential-tested against three over scripted fake fetch/DOM/audio (`tests/math/loaders.test.ts`). Remaining: the node loaders (`loaders/nodes`), and the decided "fetch runs in the worker" (NOT implemented: all fetching and decoding still runs on the main thread via the JS port)
- [ ] Image decode pipeline: `ImageLoader`, `ImageBitmapLoader`, `TextureLoader`, `CubeTextureLoader`; mip generation on GPU
- [ ] `GLTFLoader` in Odin: JSON + GLB, buffers, accessors (sparse), materials, textures, cameras, lights, scenes, animations, skins, morph targets
- [ ] glTF extensions matching Three's loader: KHR_materials_* (clearcoat, transmission, volume, ior, sheen, specular, iridescence, anisotropy, emissive_strength, dispersion, unlit), KHR_texture_transform, KHR_texture_basisu, KHR_draco_mesh_compression, KHR_mesh_quantization, KHR_lights_punctual, EXT_meshopt_compression, EXT_texture_webp/avif, EXT_mesh_gpu_instancing
- [ ] Loader results materialize as ordinary facades (same object tree, names, userData as Three's loader)
- [ ] Draco decoder (`DRACOLoader`), meshopt decoder: pick Odin port vs linked C side-module
- [ ] `KTX2Loader` with Basis transcoding to the best supported GPU format
- [ ] `HDRLoader`/`RGBELoader`, `EXRLoader`
- [ ] `OBJLoader` + `MTLLoader`, `STLLoader`, `PLYLoader`, `FBXLoader`
- [ ] Remaining `three/addons/loaders` tracked individually in `COMPAT.md`
- [ ] `OrbitControls` and the other controls (JS, operating on facades; port from Three)
- [ ] Exporters (`GLTFExporter` etc.)

**Exit**: the Khronos glTF sample models load and pixel-match Three.js; main thread stays responsive during large loads.

---

## Phase 4: Dynamic content (Tier 2)

- [x] Animation: pure TS port in `js/src/animation/`, differential-tested in `tests/math/animation.test.ts` (data classes) and `tests/math/animation-runtime.test.ts` (runtime: random trees incl. meshes, morph targets, materials, skinned meshes, uuid/nested names, `AnimationObjectGroup` roots, and objects bound to engine memory with deferred matrices, compared after every operation): `KeyframeTrack` + tracks, `AnimationUtils`, `AnimationClip`, `PropertyBinding`, `PropertyMixer`, `AnimationObjectGroup`, `AnimationAction`, `AnimationMixer`, the interpolants. Animation runs on main like three (writes go through the Object3D facade); evaluating it in the worker is not part of this port and stays an open design question (see the questions list).
- [ ] `SkinnedMesh`, `Skeleton`, `Bone`, bone textures, bind modes. Facade level done (`js/src/objects/`): `Bone`; `Skeleton` (`calculateInverses`, `pose`, `update`, `computeBoneTexture`, `getBoneByName`, `dispose`, `fromJSON`/`toJSON`); `SkinnedMesh` (`bind`, `pose`, `normalizeSkinWeights`, `applyBoneTransform`, bounds, `raycast`, bind modes with `bindMatrixInverse` refreshed in `updateMatrixWorld` and, for deferred renders, by its update hook (`core/update-hooks.ts`, run by `FrameCommit.render`; `tests/math/skinned-render.test.ts`). Remaining, engine side: skinning on the GPU (bone texture upload from `boneMatrices`, skin attributes), `SkinnedMesh` drawing; differential-tested in `tests/math/mesh-objects.test.ts`
- [ ] Morph targets (relative/absolute, morph texture path)
- [ ] `InstancedMesh` (matrix, color, morph), `BatchedMesh`, `InstancedBufferGeometry`. Facade level done: `InstancedMesh` (matrices, colors, morph texture, bounding volumes, `raycast`, `dispose`) and `BatchedMesh` (geometry/instance management, `optimize`, `setInstanceCount`/`setGeometrySize`, `setCustomSort`, bounds, `raycast`, renderer-independent multi-draw bookkeeping of `onBeforeRender`/`onBeforeShadow`), differential-tested in `tests/math/mesh-objects.test.ts`. Remaining, engine side: instanced drawing (per-instance matrix/color from `instanceMatrix`/`instanceColor`/morph texture) and multi-draw/indirect drawing for `BatchedMesh`
- [ ] `LOD`. Done at facade level (`addLevel`, `removeLevel`, `getObjectForDistance`, `update`, `autoUpdate`, `raycast`, `toJSON`, `copy`), ported tests and differential-tested; rendering needs nothing beyond its children, but the renderer must call `lod.update(camera)` for `autoUpdate` LODs per frame as three's renderer does (engine side)
- [ ] `Raycaster` on the main-thread instance: all object types, `params`, layers, `firstHitOnly`-style options, same intersection record fields and ordering as Three. Pure-JS facade done (`js/src/core/Raycaster.ts`: `set`, `setFromCamera` perspective/orthographic, `setFromXRController`, `intersectObject(s)` with recursion, layers and sorting, `params`, `near`/`far`, `camera`), ported unit tests, differential-tested field by field (`tests/math/objects.test.ts`). Remaining, engine side: move the heavy part (per-object `raycast` over engine geometry) into the main-thread query instance behind the same API
- [ ] Internal BVH per geometry and a scene-level acceleration structure for raycasts and culling
- [ ] Sync queries: `Box3.setFromObject`, `expandByObject`, bounding volumes for skinned/instanced/batched
- [ ] `MeshPhysicalMaterial`. Facade level done (`js/src/materials/MeshPhysicalMaterial.ts`, differential-tested): all properties incl. the accessor-backed `anisotropy`, `clearcoat`, `diffuseRoughness`, `iridescence`, `dispersion`, `retroreflectivity`, `sheen`, `transmission` (each bumps `version` when it crosses zero), the `ior`-backed `reflectivity`, the deprecated `iridescenceThicknessRange`, `copy`/`clone`/`toJSON`. Remaining, engine side: clearcoat, sheen, transmission, thickness/attenuation, ior, iridescence, anisotropy, dispersion, specular shading
- [x] Audio: `AudioListener`, `Audio`, `PositionalAudio`, `AudioAnalyser`, `AudioLoader`, `AudioContext` ported (`js/src/audio/`, differential-tested against three over the recording `FakeAudioContext`, `tests/math/audio.test.ts`, also through deferred renders; WebAudio stays on main). Listener and panner params are refreshed by renders through ordered update hooks (`core/update-hooks.ts`).
- [ ] Curves, `Shape`, `Path`, `ShapeUtils`, extrude/lathe/tube geometries (done), `Line2` fat lines. Done (pure TS in `js/src/extras/`, differential-tested in `tests/math/extras.test.ts`): `Curve`, `CurvePath`, `Path`, `Shape`, `ShapePath`, all ten curve classes, `Interpolations`, `ShapeUtils`, `Earcut` (+ vendored earcut), `DataUtils`, `TextureUtils`, `Controls`. The extrude/lathe/tube/shape geometries are done (`js/src/geometries/`, see the built-in geometries line). Remaining: `Line2` fat lines; `PMREMGenerator` (needs the renderer) is not ported. `extras/ImageUtils` is done (DOM paths tested against fakes in `tests/math/images.test.ts`).
- [x] `ObjectLoader`, `MaterialLoader`, `BufferGeometryLoader` (`js/src/loaders/`): every object type of the port, geometries via `fromJSON`, materials, images (data, URL, arrays), textures, skeletons, light targets, LOD, InstancedMesh/BatchedMesh, fog/background/environment, `load`/`loadAsync`/`parse`/`parseAsync`; `toJSON` -> `parse` round trips differential-tested in four loader/serializer combinations (`tests/math/object-loaders.test.ts`), and the earlier test workarounds (geometry/light utils, shadow tests) replaced by the real round trip. Node loaders (`loaders/nodes`) out of scope. Audio objects do not exist in three's ObjectLoader, so no class is missing

**Exit**: animated skinned glTF characters and instanced scenes pixel-match; raycast results equal Three's.

---

## Phase 5: Programmability (Tier 3)

- [ ] `WebGLRenderTarget`/`RenderTarget`, cube, array, 3D, MRT; `setRenderTarget`, mip/face/layer selection. Facade level done (pure TS, differential-tested in `tests/math/rendering.test.ts`): `RenderTarget`, `RenderTarget3D`, `WebGLRenderTarget`, `WebGL3DRenderTarget`, `WebGLArrayRenderTarget` (`WebGLCubeRenderTarget` needs meshes, materials and a renderer, so it is not ported yet); remaining, engine side: attachments from `textures` / `depthTexture`, `samples`/`multiview`, `setRenderTarget`, resolve/store flags and the rest of this line
- [ ] Readbacks: `readRenderTargetPixelsAsync`; sync `readRenderTargetPixels` best-effort in fallback mode; `copyFramebufferToTexture`, `copyTextureToTexture`, `initTexture`, `compile`/`compileAsync`
- [ ] GLSL translator chunk (from S8): lazy load, cache translated modules, error messages mapped back to user GLSL lines
- [ ] `ShaderMaterial` / `RawShaderMaterial`. Facade level done (`js/src/materials/`, default GLSL from `ShaderChunk`, `UniformsUtils` for `copy`, differential-tested): `uniforms`, `uniformsGroups`, `defines`, `glslVersion`, `extensions`, `defaultAttributeValues`, `lights`/`clipping`/`fog`, `uniformsNeedUpdate`, `toJSON`/`fromJSON` of all uniform types, `clone`/`copy`. Remaining, engine side: GLSL translation and binding of uniforms (all types, arrays, structs), uniform groups, `uniformsNeedUpdate`, `glslVersion`, extensions
- [ ] `onBeforeCompile` + `customProgramCacheKey`: keep Three's GLSL chunk library in the lazy chunk; when a material is patched, assemble GLSL the Three way, run the user hook, then translate
- [ ] `#include` resolution against user-modified `ShaderChunk`, `UniformsLib`, `UniformsUtils`, `ShaderLib` exports (`UniformsUtils` itself, with `cloneUniforms`/`mergeUniforms`/`cloneUniformsGroups`/`getUnlitUniformColorSpace`, and `Uniform`/`UniformsGroup` are done in `js/src/renderers/shaders/` and `js/src/core/`; `UniformsLib`, `ShaderChunk`, `ShaderLib` are not)
- [ ] `customDepthMaterial`, `customDistanceMaterial`, `scene.overrideMaterial`
- [ ] Post-processing addons: `EffectComposer`, `RenderPass`, `ShaderPass`, `OutputPass`, bloom, SSAO/GTAO, SMAA/FXAA/TAA, outline, bokeh, and the rest tracked in `COMPAT.md`
- [ ] Reflector, Refractor, Water, Sky, Lensflare and other object addons
- [ ] `renderer.state`, `properties`, `capabilities`, `extensions`, `getContext()` compatibility shims for libraries that poke at internals; document what cannot be honored
- [ ] WebXR: `renderer.xr`, `XRManager`, controllers, hands, `VRButton`/`ARButton`

**Exit**: representative custom-shader projects and the post-processing examples pixel-match.

---

## Phase 6: WebGL2 backend (moved)

Moved up on 2026-11-18 by the owner's decision: it is now the first block of Phase 2, built while the renderer is still small. The phase number is kept so existing references stay valid.

---

## Phase 7: Full interoperability

- [ ] Drive `COMPAT.md` to 100% of `three` core exports and all `three/addons`
- [ ] Types: package typings satisfy `@types/three@0.187` consumers with no errors
- [ ] `"three": "npm:locus3d"` and bundler alias both verified; ESM, CJS and CDN/importmap builds; `three/webgpu` and `three/tsl` entry points resolve
- [ ] Ecosystem runs unmodified: react-three-fiber, drei, postprocessing (pmndrs), three-mesh-bvh, troika-three-text, three-stdlib, camera-controls, rapier/cannon debug renderers, Threlte, TresJS
- [ ] Official three.js examples: port the example runner, track pass rate, fix down the list
- [ ] TSL / node materials: node graph compiling directly to WGSL (and GLSL on WebGL2); `NodeMaterial` family, `three/tsl` exports
- [ ] Deprecated-but-present APIs and warning text parity
- [ ] Baseline bump process: script that diffs a new Three release against the pinned one and opens the work list

**Exit**: pre-release interoperability run is clean; any remaining deviation is listed in `COMPAT.md` with a reason.

---

## Phase 8: Performance and 1.0 release

Build-out mode ends here: this is where extensive benchmarking against three.js happens, followed by fixing and improving existing code until it is better than three.js everywhere. Performance debts recorded during build-out are listed below as they are found.

- [ ] Performance debts noted during build-out: `Mesh` write path not re-measured after the fast-properties fix; main-single mode runs culling/sorting on the main thread (about 15 ms per frame at 100k meshes); engine re-walks parent chains and re-uploads all instances every frame; per-object main-thread heap about 2.2 KB vs three's 1.3 KB; one attribute larger than 32 MiB permanently grows engine memory

- [ ] Benchmark suite vs Three.js: many static objects, many dynamic objects, draw-call heavy, skinned crowd, instancing, large glTF load, shader compile stall, memory after load, main-thread time per frame, cold start, bundle size
- [ ] Targets: win every benchmark; record results per release in `bench/results/`
- [ ] WASM size: `wasm-opt`, dead-code audits, lazy chunks (loaders, translator, post-processing, physics) so the base download beats `three.min.js` gzipped
- [ ] Streaming compile/instantiate, WASM and pipeline caching, async pipeline creation to remove first-frame hitches
- [ ] Engine job system inside the worker (extra workers over shared memory) for culling, animation, skinning, loaders
- [ ] Docs site, migration guide (headers for cross-origin isolation, the async init, known deviations), examples
- [ ] Release pipeline: versioning tied to the Three baseline, npm publish, changelog

**Exit**: 1.0 published.

---

## Phase 9: Extensions (`locus3d/x/*`)

Beyond Three.js. Never changes the three-shaped surface.

- [ ] **Auto performance**: automatic static batching and instancing, GPU-driven culling (frustum + occlusion), automatic LOD and impostors, texture streaming and transcoding, shader warm-up
- [ ] **Collision and spatial queries**: colliders (box, sphere, capsule, convex, mesh), broadphase, raycast/shapecast/overlap, sweep tests, triggers and contact events, character-controller helper; sync via the main instance and batched async via the worker
- [ ] **Rigid-body physics**: bodies, integrator, contact solver, joints, sleeping, continuous collision; fixed-step in the worker with interpolated transforms written straight to object slots
- [ ] Debug draw for colliders, BVH, physics, culling
- [ ] API design review with the owner before implementation of each extension

---

## Phase 10: Native and desktop shells

- [ ] Native build of `core/` on wgpu-native (Linux, Windows, macOS) with a windowing layer; visual suite runs natively
- [ ] Odin-native API mirroring the scene graph for non-JS use
- [ ] Electron: verify worker + SAB (isolation headers via session config), GPU flags, packaging guide and template
- [ ] Tauri: per-platform webview matrix (WebView2, WKWebView, WebKitGTK); WebGL2 fallback where WebGPU is missing; evaluate a native-engine sidecar rendering into the window with the JS facade talking over shared memory or IPC
- [ ] Decide whether desktop shells should prefer the native engine over the WASM one

---

## Open questions (resolve as they come up, record the answer in `AGENTS.md`)


- f64 vs f32 for facade-visible transform fields (S9)
- Memory growth strategy (S5): **decided (a)**: one shared memory with a large reserved maximum (1 GiB, descending retry on RangeError), lazy grow from the worker, pools at never-moving addresses, views bound once against the current `memory.buffer` (shared buffers never detach). Non-shared fallback: `memory.toResizableBuffer()`, else full-size memory or a fallback-only growth epoch. Evidence: `spikes/s2-shared-memory/README.md`
- Draco/Basis/meshopt: Odin ports vs linked C side-modules
- How much of `renderer.getContext()` / internal `renderer.properties` poking can be honored on WebGPU
- Whether animation evaluates in the worker only, or also on main when user code reads animated values mid-frame
- Translator: S8 recommends naga (GLSL in, WGSL out) behind our own glue layer, about 275 KB brotli as a lazy chunk; evidence in `spikes/s8-glsl-wgsl/README.md`. Owner approved Rust for this one chunk (2026-11-17) on condition that package users never need it: ship the chunk prebuilt. Known gaps for Phase 5: `gl_PointCoord`, clip-space z remap and `gl_FragCoord` y flip, GLSL ES 1.00, dynamic sampler-array indexing, scope-aware rewriting, poor validator diagnostics
- TSL: full node system port vs a narrower compatibility layer
