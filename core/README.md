# core/

Odin engine, platform-neutral: nothing here may import browser or JS specifics. Subpackages are added only when they contain code. Unit tests live in their own packages under `tests/odin/` (a `_test.odin` file here would be compiled into the wasm build).

- `version/`: engine version constants.
- `abi/`: GENERATED from `tools/layout/schema.ts` (`pnpm layout`): every shared-memory record, enum and capacity, with `#assert`ed offsets. Never edit by hand.
- `scene/`: engine names for the shared State records (live, commit and render copies share one layout), record id ranges, scene-graph walks.
- `frame/`: the commit channel and applying a commit to the render state (protocol: `js/src/runtime/frame-protocol.ts`).
- `rhi/`: WebGPU device lifecycle, buffers, pipelines, passes (`vendor:wgpu`). Nothing above it calls a GPU API.
- `drawlist/`: GPU-free draw list: camera-relative per-mesh instances and instanced-draw batches built from the render state.
- `render/`: the Phase 0 unlit renderer drawing the draw list through `rhi` (one instanced draw per batch).
