# platform/web/

The `js_wasm32` entry package: decides which `core/` procs are exported to JS and owns the engine's static memory regions. Built by `tools/build.sh` into `dist/locus3d.wasm` (shared memory, worker-shared mode) and `dist/locus3d-single.wasm` (non-shared memory, main-single mode); same code and ABI.

- `main.odin`: exported entry points (`engine_init`, `gpu_start`, `frame_apply`, `frame_render`, `query_*`, `probe_*`).
- `engine.odin`: the one engine-wide static (`engine`) and which thread may touch each region.
- `instance.odin`: once-only engine init and the query instance's own stack/TLS regions (AGENTS.md multi-instance rules).
- `host.odin`: imports from the JS host (`locus_host`).
- `abi.odin`: the `abi_*` exports, which are only link-time addresses of the statics. Every offset, size, stride, capacity and enum value comes from `core/abi` / `js/src/abi/abi.ts`, generated from `tools/layout/schema.ts`.

The JS side of this package lives in `js/src/runtime/` (import table, wgpu.js adapter, worker bootstrap, frame protocol).
