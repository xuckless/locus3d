# S1: Odin + WebGPU (`vendor:wgpu`) in a Worker

Result: **PASS in Chromium (Playwright chromium-headless-shell, `gpu` profile).** Firefox and Safari were not tested.

An Odin `js_wasm32` module drives `vendor:wgpu` from a dedicated Worker and draws one triangle (255,128,0) on a clear color (26,51,102) into an OffscreenCanvas transferred from the main thread. The main thread makes no WebGPU calls (`main.js` only calls `transferControlToOffscreen()` and `postMessage`).

## Run

```
spikes/s1-wgpu-worker/build.sh [--release]      # writes triangle.wasm, copies odin.js + wgpu.js into vendor/
pnpm exec tsx spikes/s1-wgpu-worker/check.ts    # serves the folder, screenshots #canvas, asserts pixels; non-zero exit on failure
```

Output of the last run:
```
profile=gpu size=256x256 center=255,127,0 corner=25,51,102 bottom-right=25,51,102
PASS
```
(center is 127 not 128 from float rounding; tolerance is 3.)

**Profile note (resolved).** Blank screenshots under `swiftshader` were caused by the old profile flags (`--use-angle=swiftshader`, GL-on-SwiftShader), which the compositor cannot share with Dawn's Vulkan surface. `tests/visual/config.ts` now runs ANGLE on Vulkan-over-SwiftShader and this check passes under both `swiftshader` and `gpu`. The check uses the shared default profile; `LOCUS_CHROMIUM_PROFILE=gpu` selects the real GPU.

## Workarounds

- **`window`/`document` in a Worker.** odin.js and wgpu.js end with `window.odin = ...`, and odin.js's frame loop uses `window.requestAnimationFrame`. `worker.js` sets `globalThis.window = globalThis` before `importScripts`. rAF exists in dedicated workers in Chromium. No copies are patched; `build.sh` copies the toolchain files verbatim into `vendor/` (gitignored).
- **Surface from an OffscreenCanvas.** wgpu.js's only surface constructor is `wgpuInstanceCreateSurface` with a `SurfaceSourceCanvasHTMLSelector`, which does `document.querySelector(sel)` and `instanceof HTMLCanvasElement`. The worker defines a stub `document.querySelector` returning the transferred OffscreenCanvas and `HTMLCanvasElement = OffscreenCanvas`. Odin side is unchanged (`selector = "#canvas"`). `wgpuSurfaceConfigure` sets `surface.width/height`, which works on OffscreenCanvas; size is passed from Odin as constants.
- **wgpu imports.** Not wired by `runWasm` itself: `new odin.WebGPUInterface(mem)` then `runWasm(path, null, { wgpu: gpu.getInterface() }, mem)`. Import module name is `wgpu`. The `odin.WasmMemoryInterface` must be shared between both.
- **Async adapter/device.** wgpu.js resolves `requestAdapter`/`requestDevice` promises and invokes the Odin callback through the function table (needs `-extra-linker-flags:"--export-table"`; the callbacks run after `_start` returns, so a `main` that returns is fine). Callbacks are `proc "c"` and set `context = runtime.default_context()`. Setup is one explicit `Phase` enum (`Requesting_Adapter`, `Requesting_Device`, `Ready`, `Failed`) advanced by the callbacks; the exported `step` (called by odin.js each rAF) draws only when `Ready`. Use `CallbackMode.AllowSpontaneos` (spelled that way in the bindings).
- **wasm-opt.** `wasm-opt -O3 --all-features` (as in `tools/build.sh --release`) enables compact imports, and Chrome stable rejects the module ("Invalid import kind 127"). Use `--all-features --disable-compact-imports`. The repo's `tools/build.sh` has no imports yet but will hit this.
- **Console.** Odin `fmt.println` works inside the worker (odin_env `write` goes to `console`), but it pulls in about 700 KB of debug wasm; it was only used while debugging and is not in the final source.

## Size

Triangle module, `-target:js_wasm32` with `--export-table`, entry point on:

| build | bytes | gzip -9 |
|---|---|---|
| debug (`-debug -o:none`) | 139,616 | 58,851 |
| release (`-o:speed` + wasm-opt -O3) | 17,903 | 8,265 |

The JS glue is separate: odin.js is 2,302 lines and wgpu.js 3,504 lines, unminified.

## Recommendations for `platform/web`

- Keep the shim in the worker bootstrap, not in copies of the vendor files; pin the two files from `$ODIN_ROOT` at build time (as `build.sh` does).
- Prefer a small wrapper in our own JS that supplies `document.querySelector`-style surface lookup keyed by name, so the same Odin `SurfaceSourceCanvasHTMLSelector` path works on main-thread fallback (real canvas) and in the Worker (OffscreenCanvas). Both paths in AGENTS.md then share one Odin code path.
- Do not use odin.js's `runWasm` as-is for the production worker if shared memory is needed (S2): it creates its own memory via `WasmMemoryInterface`; pass a prepared interface (it accepts one) and link with `--import-memory`.
- Odin owns the async state machine (the `Phase` enum above); JS only needs to call `exports.step`. The facade's `await renderer.init()` can resolve on a `postMessage` from Odin when `Ready` is reached (not implemented here; the spike only posts "started" after `_start`).
- Release pipeline: `--disable-compact-imports` is mandatory.

## Unverified

Firefox, Safari, other Chromium versions, canvas resize/reconfigure, device loss, shared-memory builds (S2's scope).
