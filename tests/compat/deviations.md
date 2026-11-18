## Known deviations from three.js

Hand-maintained; `pnpm compat` copies this section into `COMPAT.md`. Every observable difference from three r187 that is not simply "missing" goes here, with the reason. Remove an entry when it is fixed.

### Accepted by design

- The engine starts asynchronously. `init()` (and `renderAsync`) follow `WebGPURenderer`: they start it and resolve when it is ready. `render()` before that (both renderers; `WebGLRenderer` code never calls `init()`) starts it too and holds the newest `(scene, camera)`: once the engine is ready that pair is rendered once, with the renderer state of that moment, and earlier held frames are dropped. `WebGPURenderer.render` before `init` also logs three/webgpu's warning. `setAnimationLoop` on `WebGPURenderer` awaits `init()` first, as three/webgpu does.
- GPU readbacks are asynchronous (`readRenderTargetPixelsAsync`); the synchronous variant is best-effort in fallback mode only.

### Object3D and transforms (open; each is a bug to fix or a decision to record)

1. On an object's `position`, `scale`, `quaternion`, `matrix` and `matrixWorld`, the fields `x`/`y`/`z`, `_x`…`_w` and `elements` are own accessors, not data properties, and the objects carry extra non-enumerable fields (`_a`, `_i`, `_t`, `_k` on position/quaternion/scale), visible to `Object.getOwnPropertyNames`/`Reflect.ownKeys`. Prototype, constructor, own enumerable keys and their order, `Object.entries`, `for…in`, JSON, spread, `Object.assign`, `hasOwnProperty` of the value fields and `structuredClone` match three (`tests/math/object3d.test.ts`). Kept by measurement: data properties would need a per-frame walk over every object at commit (8.9 ms at 100k objects even when nothing changed, 75 ms at 1M), while the accessors cost one store plus two dirty-byte stores per write (`bench/results/s4-write-path-*`).
2. On `Object3D`, `matrix`, `matrixWorld`, `visible`, `matrixAutoUpdate`, `matrixWorldAutoUpdate`, `matrixWorldNeedsUpdate` and `pivot` are own accessors; `modelViewMatrix`/`normalMatrix` are lazy getters; each object has one extra non-enumerable field.
3. An `elements` array reference held across a `render()` and read later directly can show stale values until the matrix is next accessed through its owner.
4. Assigning `object.parent` directly, or mutating `object.children` directly, is not seen by the engine. Assigning a different `Matrix4` instance to `matrix`/`matrixWorld` loses engine tracking.
5. `add`/`remove`/`attach` and toggling `matrixAutoUpdate` cost O(subtree) rather than O(1). Results are identical.
6. `Object3DEventMap.child` is typed `any`.
7. A `Scene` that itself has a parent is updated but not drawn.
8. Worker mode, when an object pool is exhausted in a frame: objects created that frame are first drawn one frame late.
9. More than four scene roots merged into one unconsumed commit: the newest replaces the last.
10. Exhausting the material or geometry pool within one engine wake throws.
11. When the per-commit matrix list is full, exposed objects keep stale engine copies for one commit.
12. One object cannot be rendered by two renderers (throws).
13. (fixed: `Mesh.toJSON` serializes its geometry as three does; see the geometry section below for what remains.)

### Cameras and lights (facade level)

14. (fixed: `OrthographicCamera` has no extra field; the renderer reads `projectionMatrix` and `matrixWorldInverse`.)
15. (fixed: `Camera.matrixWorldInverse` equals three's across deferred renders: `FrameCommit.render` runs the `updateMatrixWorld` override bodies of the deferred root's objects as update hooks, `js/src/core/update-hooks.ts`; cost per render: one pass over registered objects (cameras, skinned meshes, three helpers, spatial audio), no walk over other objects.)
16. `ArrayCamera` renders throw (not supported yet, Phase 2: one draw list per sub-camera viewport); every other camera draws with its `projectionMatrix`/`matrixWorldInverse` (any projection, view offset, zoom, both coordinate systems, reversed depth).
17. The lights and their shadows are complete at facade level only: nothing is lit, shadow maps (`LightShadow.map`, `mapPass`) are never created by the engine, and `LightShadow.biasNode` is stored as given (no node system). `CubeCamera` is not ported (it needs a renderer and render targets).

### Geometry and attributes

The data path is described in `js/src/core/geometry-binding.ts` (DESIGN). Facade behaviour is differential-tested against three (`tests/math/geometry.test.ts`); these are the remaining observable differences.

18. `count` and `version` of `BufferAttribute`/`InterleavedBuffer`, `index`, `attributes` and `groups` of `BufferGeometry`, and `start`/`count` of `drawRange` are own enumerable accessors, not data properties (visible to `Object.getOwnPropertyDescriptor`). Values, key order, `Object.keys`/`entries`, JSON, spread and `structuredClone` match three. They let a renderer see changes without a per-frame walk.
19. After a geometry was first rendered, changes the accessors cannot see reach the engine only with the geometry's next tracked change (`setAttribute`, `setIndex`, `addGroup`, `clearGroups`, `setDrawRange`, `drawRange.start/count =`, assigning `index`/`attributes`/`groups`): replacing or deleting a key of `geometry.attributes` directly, editing `groups` entries or pushing to `groups`, replacing the `drawRange` object, changing an `InterleavedBufferAttribute`'s `offset`/`itemSize` or an attribute's `itemSize`. Assigning `mesh.geometry`, `mesh.material` (one material or an array), `renderOrder`, `frustumCulled` or `layers`/`layers.mask` is seen; replacing or mutating an element of a material array in place (`mesh.material[1] = m`) is not seen until `mesh.material` is assigned again.
20. Uploads follow three's WebGL rules: a source is uploaded when its `version` moved past the uploaded one (WebGPU's per-frame re-upload of `DynamicDrawUsage` attributes is not emulated, which is invisible unless the array is changed without `needsUpdate`). The first upload is whole and keeps `updateRanges`; later ones upload only the ranges (widened to 4-byte bounds) and clear them. A changed byte length with `needsUpdate` re-creates the GPU buffer (three's WebGL renderer reports an error). `onUploadCallback` runs during `render()`, after the copy into staging, not after the GPU transfer.
21. A geometry that was `dispose()`d and is rendered again is drawn one frame later than in three (the engine asks main to rebind it through the geometry request ring).
22. Staging: at most 32 MiB of attribute data per commit buffer (`STAGING_BUDGET_BYTES`); sources beyond that appear in the following frames. A single source larger than the budget is staged alone and grows engine memory by its size per commit buffer for good (wasm memory never shrinks; the staging is reused afterwards). A source larger than the staging pool can address (`MAX_POOL_CHUNKS` MiB) is reported with `console.error` and not drawn. Worker mode: an upload that needs staging the engine has not grown yet waits for the next `render()` call (nothing schedules an extra frame).
23. Drawn so far: `position` (`Float32Array`, `itemSize` 2–4, plain or interleaved), `color` (float or normalized 8/16-bit, 3 or 4 components), `Uint16`/`Uint32` indices, `drawRange`, and geometry `groups` with material arrays (one draw per group). `uv` and `normal` reach the engine's vertex views but no shader reads them yet (textures and lights). Not drawn yet: other position formats (`warnOnce`), `Uint8` indices, `GLBufferAttribute`, instancing (`InstancedBufferGeometry.instanceCount`, `InstancedBufferAttribute`), morph attributes, `indirect`. `boundingSphere` is read when the geometry record is written (computed then if null): changing it later without a tracked geometry change is not seen by frustum culling.
24. A geometry or attribute cannot be used by two renderers (throws).

25. (fixed: `SkinnedMesh.bindMatrixInverse` is refreshed through its update hook, `js/src/core/update-hooks.ts`; `tests/math/skinned-render.test.ts`.)

### Renderer (Phase 2 step 1: renderer core)

`WebGLRenderer` and `WebGPURenderer` are one facade over the engine (`js/src/renderers/Renderer.ts`); `renderer-profiles.ts` (main) and `core/render/facade.odin` (engine) hold where three's two renderers differ, and the engine reproduces each one's arithmetic (WebGL: sRGB conversion in the shader before fog and blending, 8-bit blending; three/webgpu: linear RGBA16F target, output pass with three's RenderOutputNode). Only `MeshBasicMaterial` without textures is drawn so far.

26. One drawing buffer per animation frame: when `render()` runs several times before the engine draws (split-screen scissor/viewport renders, `autoClear = false` overlays), only the last call is shown. Each drawn frame starts from a fresh buffer (transparent black, depth and stencil at their clear values), as a canvas without `preserveDrawingBuffer` does; `autoClear = false` therefore does not keep the previous frame. Phase 5 (one command list per render call).
27. `renderer.clear()`, `clearColor()`, `clearDepth()`, `clearStencil()` and `clearAsync()` take effect with the next `render()` (the drawing buffer lives in the engine).
28. `onBeforeRender`/`onAfterRender` of objects run on main in registration order, all before the frame is committed and all after it, not interleaved with the sorted draws; each runs once per render item (per drawn geometry group) with three's arguments (`tests/runtime/page/renderer.ts` compares them with three's). Transforms written by `onBeforeRender` reach the engine with the next commit (they do in three's frame). Callbacks are found through an accessor on `Mesh.prototype` (assigning one registers the object); a class that overrides them as methods is detected when its node is written.
29. `renderer.info.render.calls`/`triangles` are counted by the engine (equal to three's WebGLRenderer, `tests/runtime/page/renderer.ts`) and are those of the newest frame the engine drew: in worker mode they can be one frame behind `render()`. `info.memory.textures`, `info.render.points/lines` are 0; `info.programs` is null.
30. `InstancedMesh`, `SkinnedMesh` and `BatchedMesh` are not drawn (`warnOnce`; Phase 3 and later). Materials other than `MeshBasicMaterial` are not drawn (`warnOnce`, Phase 2 lit materials); `wireframe` draws filled (`warnOnce`); `dithering`, `toneMapping` other than `NoToneMapping`, `outputColorSpace` other than sRGB/linear sRGB, clipping planes and `scene.background` textures are ignored with a `warnOnce` (Phase 2).
31. Program features (`vertexColors`, `fog`, `alphaTest > 0`, OPAQUE, `premultipliedAlpha`, `alphaToCoverage`) are latched when `material.version` changes (`needsUpdate = true`), as `WebGLRenderer` recompiles only then; three/webgpu would also pick up some of them without `needsUpdate`. Uniforms and render state (color, opacity, alphaTest value, blending, side, depth, stencil, polygon offset, colorWrite, transparent, visible) apply on the next render.
32. `alpha: true` with `premultipliedAlpha: false` composites as premultiplied (WebGPU canvases have no straight-alpha mode; `warnOnce`).
33. `SubtractiveBlending`/`MultiplyBlending` with `premultipliedAlpha: false` (an error in three) draw without blending; three's WebGLRenderer keeps the previous draw's blend state in that case.
34. Not supported yet, each throws (or rejects) `locus3d: … is not supported yet (TODO Phase …)`: `getContext()`, the `context` parameter, `logarithmicDepthBuffer`, rendering with an `ArrayCamera`, `setRenderTarget(target)`, `setOpaqueSort`/`setTransparentSort`, `compile`/`compileAsync`, `renderBufferDirect`, `readRenderTargetPixels(Async)`, `copyFramebufferToTexture`, `copyTextureToTexture`, `initTexture`, `initRenderTarget`, `setEffects`, `forceContextLoss`/`forceContextRestore`. `preserveDrawingBuffer: true` warns and has no effect. `capabilities` and `extensions` are minimal shims (`extensions.has()` is false for every name).
35. In worker mode the canvas was transferred to the engine worker: `domElement.width`/`height` are own accessors that report what `setSize`/`setDrawingBufferSize` set (the worker resizes the OffscreenCanvas).

### Types (pinned in `types.test.ts` files with the reason)

- `@types/three` omits members three's JavaScript has (for example `Vector4.clampLength`, `Quaternion._x`, `Interpolant._cachedIndex`), so `@types/three` values are not always assignable to ours; ours are assignable to `@types/three` except where pinned.
- `Light` and `LightShadow` are `abstract` as in `@types/three` (three's JavaScript can instantiate them); `LightShadow.biasNode` is `any` because only `any` is assignable to `@types/three`'s `Node` before the node system exists.
- Buffer attributes and geometries (`js/src/core/geometry-types.test.ts`): `@types/three` omits `_normalizationScale`/`_normalize`/`_denormalize`, so its attributes and geometries are not assignable to ours; `const g: THREE.BufferGeometry = new BufferGeometry()` needs the explicit `<NormalBufferAttributes>` (the annotation drives inference to the constraint); `BufferGeometry.indirect` is `any` (`@types/three` names the WebGPU-only `IndirectStorageBufferAttribute`); `InterleavedBuffer.copyAt` takes `any` (`@types/three` says `InterleavedBufferAttribute`, three reads an `InterleavedBuffer`).
- Where `@types/three` is narrower than runtime (for example `Ray.distanceToPlane` typed `number` though it can return `null`), we match `@types/three`.

### Loaders

- `parse` is last in the own-property order of `Loader.prototype` instead of three's position.
- `ObjectLoader.parseObject` also accepts @types/three's `(data, geometries, materials, animations)` overload (which omits `textures`); at runtime the fifth/fourth argument order is three's.
- `getTypedArray` (three's `utils.js`) lives in `js/src/utils.ts` and is not exported from the main entry, as in three.

### Helpers

- Deferred renders differ from three in two order-dependent corners: an empty `Box3Helper.box` makes three skip the whole subtree update of the helper (ours still updates it), and `SkeletonHelper` reads the bones' newest world matrices even when the scene visits the helper before the bones (three would use the previous ones).
- `helper.matrix` aliases the target's `matrixWorld` (light, camera, skeleton root) as in three; the same limits as deviation 4 apply.
- All helpers are line/mesh geometry: they draw once the engine draws `Line*`/`Mesh` with wireframe (status `partial`).
- `AnimationMixer`'s `_root` and the other internals @types/three marks `protected` are public in ours (the mixer's friends read them), so `AnimationMixer`/`AnimationAction` and @types/three's declarations are not assignable to each other (pinned in `js/src/animation/types.test.ts`). Animated writes of non-numbers into `position`/`scale`/`quaternion` through `fromArray` (booleans, strings) are stored as numbers by the accessor-backed engine fields, while three stores the raw value; tracks only ever write numbers there.
