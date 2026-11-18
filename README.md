<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/logo-dark.svg"/>
  <img src="docs/readme/logo-light.svg" alt="locus3d" width="260"/>
</picture>

**A drop-in Three.js replacement with the engine in WebAssembly**

Pre-alpha: a thin slice renders, most of the API only exists as a facade, and nothing is published to npm.

<a href="https://github.com/xuckless/locus3d/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/xuckless/locus3d/ci.yml?branch=main&style=flat-square&label=CI"/></a> <a href="#license"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-7aa2f7?style=flat-square"/></a>

[Roadmap](TODO.md) · [Compatibility](COMPAT.md) · [Deviations](tests/compat/deviations.md) · [Architecture rules](AGENTS.md)

</div>

## Swap one import

The goal is the same API as [Three.js](https://threejs.org) (pinned to r187), so existing code keeps working while the work moves off the main thread. Where behaviour differs from Three.js it is listed in [the deviations](tests/compat/deviations.md); every other difference is a bug.

<img src="docs/readme/dropin.svg" alt="Changing the import from three to locus3d keeps the same API and runs the engine in WASM" width="480"/>

## Rendering happens in a worker

The engine is written in [Odin](https://odin-lang.org) and compiled to WASM. Scene objects are JavaScript classes that read and write typed-array views of the engine's memory, so `mesh.position.x = 5` is a memory store, not a call. `renderer.render()` commits the changed state and the worker draws it with WebGPU.

<img src="docs/readme/architecture.svg" alt="Your code writes through facades into shared memory; render() commits a snapshot and the worker reads it and draws to a WebGPU canvas" width="480"/>

## Works without cross-origin isolation

The worker path needs `SharedArrayBuffer`, which browsers only give to pages served with `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp`. Without those headers the same WASM module runs on the main thread. Both paths are tested and the choice is automatic.

<img src="docs/readme/fallback.svg" alt="With cross-origin isolation the engine runs in a worker; without it the same module runs on the main thread" width="480"/>

## Where it stands

locus3d is **pre-alpha** and not usable as a Three.js replacement yet. Phase 0 of [the roadmap](TODO.md) is done apart from the Safari run and a first real CI run; the core runtime and the renderer core are under way.

- **Renders today:** untextured `MeshBasicMaterial` meshes through `WebGLRenderer` and `WebGPURenderer` facades: indexed, interleaved and vertex-colored geometry, `drawRange` and groups, orthographic and perspective cameras, blending, sides, alpha test, fog, layers, render order, frustum culling, scissor/viewport and MSAA, in both run modes.
- **Does not render yet:** lit materials, textures, lines, points, sprites, instancing, skinning, shadows, post-processing, custom GLSL. Those classes exist and match Three.js as JavaScript, but the engine ignores them.
- **Pure logic is complete:** math, curves and shapes, animation, loaders, audio, `Raycaster`, `EventDispatcher` and friends are differential-tested against `three@0.187.0`.
- **Numbers:** `pnpm test` runs 7,725 Vitest tests. [COMPAT.md](COMPAT.md) tracks all 1,899 exports of `three`, `three/webgpu` and `three/tsl`: **342 done, 54 facade, 43 partial, 1,460 missing**. The main `three` entry is 342 of 443 `done`.

| Status | Meaning |
| --- | --- |
| `done` | complete end to end: pure logic that matches Three.js, or a feature the engine uses and a visual scene covers |
| `facade` | behaves like Three.js and is differential-tested, but the engine does not consume or render it yet |
| `partial` | implemented, part of the behaviour or API is still absent |
| `missing` | not implemented |

Browsers, as tested in [the cross-browser results](tests/crossbrowser/RESULTS.md): **Chromium** is verified (WebGPU is required). **Firefox** (and Zen) work only with `dom.webgpu.enabled` set; with default settings on Linux there is no WebGPU and `init()` rejects with a message. **Safari** is untested: the run could not start a session. A WebGL2 backend, which would help Firefox, is planned but not started.

## Try it

Pre-alpha, not on npm. The API is meant to be a swap of the import:

```js
import * as THREE from 'locus3d';   // instead of 'three'

const renderer = new THREE.WebGLRenderer({ canvas });
await renderer.init();              // the accepted difference: the engine starts asynchronously

const scene = new THREE.Scene();
const camera = new THREE.PerspectiveCamera(60, canvas.width / canvas.height, 0.1, 100);
const mesh = new THREE.Mesh(new THREE.BoxGeometry(), new THREE.MeshBasicMaterial({ color: 0xff8800 }));
scene.add(mesh);

mesh.position.x = 5;                // a memory store plus a dirty bit
renderer.render(scene, camera);     // commits the frame; the worker draws it
```

`render()` before `init()` has finished holds the newest frame instead of drawing. `locus3d/webgpu` mirrors `three/webgpu` (`WebGPURenderer`). See [the deviations](tests/compat/deviations.md) for the full list.

## Build and test

Needs Linux x86_64 (the pinned toolchain is Linux-only), Node 22, [pnpm](https://pnpm.io), and `clang` for the Odin tests. No sudo and no global installs: the toolchain goes into `tools/toolchain/`.

```sh
tools/install-toolchain.sh            # pinned Odin, wasm-ld, wasm-opt (idempotent, checksum-verified)
pnpm install
pnpm exec playwright install chromium # once, for the browser tests
tools/build.sh                        # engine to dist/*.wasm, then the JS package
pnpm test                             # Vitest unit and differential tests
pnpm typecheck
tools/test-odin.sh                    # Odin unit tests
pnpm test:runtime                     # browser runtime tests in Chromium
pnpm test:visual                      # pixel-diff every scene against Three.js
```

`pnpm compat` regenerates [COMPAT.md](COMPAT.md) from `tests/compat/status.json`. [AGENTS.md](AGENTS.md) has the decided architecture, the code rules and every command.

## Performance

`pnpm bench` compares the object write path against Three.js and writes its results to `bench/results/`. They are not a like-for-like comparison: the engine does less work than Three.js's renderer does today, because most of what Three.js draws is not implemented yet.

## Contributing and notices

Roadmap items live in [TODO.md](TODO.md); add new work there. Code translated from other projects says so in its file header, and the notices are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md): [three.js](https://threejs.org) (MIT), [wamr3d](https://github.com/aymen94/wamr3d) as a reference for the WASM port, [Odin](https://odin-lang.org)'s `vendor/wgpu` glue, and [earcut](https://github.com/mapbox/earcut) as vendored by three.js.

## License

[MIT](LICENSE).
