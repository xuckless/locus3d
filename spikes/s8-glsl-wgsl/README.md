# S8: GLSL to WGSL translator for the lazy "custom GLSL" chunk

Spike result: **naga (Rust, `glsl-in` + `wgsl-out`, wasm32) is viable, but only behind a real glue layer**
(preprocess, ES 3.00 to Vulkan-GLSL rewrite, binding assignment, sampler splitting, reflection).
With that glue (a ~10 KB minified TS prototype in `glue/`), the full MeshStandardMaterial vertex+fragment GLSL
that three r187 generates (map + directional light + shadows) translates, and **Chromium's real WebGPU accepts the
WGSL and builds a render pipeline from it**. Without the glue, naga rejects essentially all of three's GLSL.

Everything below was measured on this machine (Fedora x86_64, Node 22.23.1, Playwright Chromium 159 headless shell on
the `swiftshader` profile from `tests/visual/config.ts`, i.e. Dawn/Tint on software Vulkan). "Browser-validated" means
`device.createShaderModule` + `getCompilationInfo()` reported no errors, and for the naga path additionally
`createRenderPipeline({layout:'auto'})` on the vertex+fragment pair succeeded (this checks interstage matching and
resource binding). Visual equivalence was **not** tested (out of scope).

## Corpus (one table: `corpus/manifest.json`)

| id | what | source |
|---|---|---|
| three/standard_map_shadow | MeshStandardMaterial, `map`, DirectionalLight + shadow map (99 KB GLSL) | captured from `gl.shaderSource` in Chromium, three 0.187.0 |
| three/standard_depth_pass | the MeshDepthMaterial program three compiles for the shadow pass | same capture |
| three/basic | MeshBasicMaterial (shadow-map define on) | same capture |
| user/shadermaterial | ShaderMaterial: sampler2D, varying, `uTime` animation (with three's prefix) | same capture |
| user/rawshadermaterial | RawShaderMaterial, `glslVersion: GLSL3` | same capture |
| user/onbeforecompile | MeshStandardMaterial patched at `#include <begin_vertex>` | same capture |
| hard/* (12) | samplers (2D/Shadow/Cube/2DArray/3D), uniform arrays+structs, gl_VertexID/InstanceID/PointSize, gl_FragCoord/FrontFacing/FragDepth, gl_PointCoord, discard + dFdx/dFdy/fwidth, texelFetch/textureSize/textureLod/Grad/Offset + isampler2D, MRT (3 outputs), `layout(std140)` UBO, `#ifdef/#if/#define` macros + precision qualifiers, non-constant loop bounds, `attribute mat4` via `#define USE_INSTANCING` | hand-written, GLSL ES 3.00 |
| invalid/* (3) | syntax error line 5; type mismatch only (line 6); type mismatch + undeclared id (lines 6, 7) | hand-written |

Hard fragment-only cases are paired with `corpus/stub.vert.glsl` (declares all varyings used), vertex-only with `stub.frag.glsl`.
Capture: `scripts/capture-three.ts` (Playwright, flags imported from `tests/visual/config.ts`); the captured files are committed.

## Results

### Candidate A: naga 30.0.2 compiled by us (`naga-glue/`) + TS glue (`glue/`)

| id | translates | browser module (v / f) | browser pipeline | median ms (vs+fs, Node) |
|---|---|---|---|---|
| three/standard_map_shadow | yes | OK / OK | OK | 15.8 (cold 36) |
| three/standard_depth_pass | yes (needs `modf` polyfill) | OK / OK | OK | 5.8 |
| three/basic | yes | OK / OK | OK | 4.3 |
| user/shadermaterial | yes | OK / OK | OK | 1.5 |
| user/rawshadermaterial | yes | OK / OK | OK | 0.7 |
| user/onbeforecompile | yes | OK / OK | OK | 14.4 |
| hard/samplers | yes | OK / OK | OK | 1.1 |
| hard/uniform_arrays_structs | yes | OK / OK | OK | 1.1 |
| hard/builtins_vert | yes (gl_PointSize statement dropped by glue) | OK / OK | OK | 0.4 |
| hard/builtins_frag | yes | OK / OK | OK | 0.6 |
| hard/pointcoord | **no**: naga `Unsupported builtin value: PointCoord` | n/a | n/a | n/a |
| hard/discard_derivatives | yes | OK / OK | OK | 0.7 |
| hard/texelfetch | yes | OK / OK | OK | 0.9 |
| hard/mrt | yes | OK / OK | OK | 0.6 |
| hard/ubo | yes | OK / OK | OK | 0.6 |
| hard/ifdef_precision | yes | OK / OK | OK | 0.7 |
| hard/loops | yes | OK / OK | OK | 1.0 |
| hard/instancing_mat4_attribute | yes (glue splits `mat4` attribute into 4 vec4) | OK / OK | OK | 5.3 |
| invalid/* | rejected (as intended) | | | 0.4 |

17 of 18 valid corpus entries translate and are browser-validated; the one failure is `gl_PointCoord`
(WebGPU has no point sprites; the engine has to draw points as quads anyway).
Time = preprocess + rewrite + naga parse/validate/WGSL write, median of 15 warm runs in Node/V8 (not measured inside Chromium; same engine, expect similar).
wasm compile+instantiate: 3.9 ms first, 1.1 ms after (Node).

### Sizes (`scripts/sizes.sh`; wasm-opt = binaryen 133 `-Oz --all-features`)

| artifact | raw | wasm-opt | gzip -9 | brotli -q11 |
|---|---|---|---|---|
| **naga-glue (ours: glsl-in + wgsl-out + pp-rs + JSON)** | 1,006,366 | 871,623 | 337,074 | **270,691** |
| TS glue, minified (esbuild) | 10,692 | | 4,135 | 3,842 |
| naga-wasm npm 30.2.0 (all frontends/backends) | 2,053,200 | 2,043,058 | 756,883 | 591,185 |
| glslang-wasm npm 1.1.1 (glslang 16.6.0 + SPIRV-Cross) | 2,011,235 | 1,996,006 | 636,494 | 489,423 |
| naga-wasi-cli npm 0.1.0 (WASI CLI) | 2,186,871 | 1,913,862 | 690,277 | 541,663 |
| @webgpu/glslang 0.0.15 (2020 build) | 943,680 | 910,770 | 298,453 | 234,906 |

Our build uses `opt-level="z"`, LTO, `panic="abort"`, strip (`-O3`: 1.29 MB raw, `-Os`: 1.12 MB). wasm-opt output was re-run through the corpus: byte-identical WGSL.
Chunk to ship for candidate A: about **275 KB brotli** (wasm + glue). Dropping `spv-in` saved only ~1 KB; naga's IR + validator + WGSL writer + glsl parser dominate.

### All candidates

| candidate | exists / maintained (verified from registries 2026-11-17) | works here | notes |
|---|---|---|---|
| **A. naga crate + own wasm wrapper + glue** | naga 30.0.2 on crates.io, updated 2026-11-12, part of gfx-rs/wgpu (pushed 2026-11-17, active); MIT OR Apache-2.0 | **yes, see above** | only candidate with WGSL-side reflection (we write it, ~100 lines Rust: uniform struct members with offsets, bindings, entry-point IO) |
| B. `naga-wasm` npm 30.2.0 (kekkon-nexus, MIT OR Apache-2.0, repo active 2026-11-13, 0 stars, single maintainer) | yes | **yes as the translator**: glue output through `parseGlsl -> validate -> writeWgsl` gives 17/17 browser-valid module pairs (same frontend; 3.0-7.2 ms for standard map+shadow, naga only) | 2 MB (all backends), wasm-bindgen API; no GLSL preprocessor exposed, no WGSL uniform/binding reflection (only GLSL-output reflection), no `compact` (unused globals stay), `engines: node >= 24.12`. We would still need our own preprocessor |
| C. `naga-wasi-cli` npm 0.1.0 | one release (2026-04), repo moved | not run | WASI CLI, same naga, file-in/file-out; unsuitable for a browser chunk |
| D. `glslang-wasm` npm 1.1.1 (1hue, glslang 16.6.0, MIT + glslang/SPIRV-Cross licences, repo active 2026-11-02, 0 stars) -> SPIR-V -> naga `spv-in` | yes | **raw three GLSL: 0/19 pairs** (see below); with our glue output (vulkan client, `#version 450`) 13 of 17 pairs translate and are browser-valid | emits SPIR-V only; SPIRV-Cross in the package outputs GLSL, not WGSL. Needs the same glue as A (loose uniforms, combined samplers) plus a 2 MB second wasm. Strictness is a plus (real type checking) but it also rejected valid three code (overload precision rules, samplerless functions need an extension) and mat/entry-point cases. Not worth it as the translator |
| E. `@webgpu/glslang` 0.0.15 | built March 2020, no later release | not run to completion (a Node probe hung and was killed) | SPIR-V only, 2020 glslang; dead end |
| F. Tint (Dawn) standalone | **could not verify**: I found no npm/wasm package, and did not build Dawn. Tint reads WGSL and SPIR-V; I could not confirm any GLSL input | not evaluated | would be glslang(+glue)->SPIR-V->tint, i.e. D with a bigger build |
| G. shaderc / SPIRV-Cross | `shaderc` on npm is a 0.0.1 security placeholder; SPIRV-Cross (Apache-2.0, active) writes GLSL/HLSL/MSL, I could not confirm a WGSL backend | not evaluated | |
| H. SPIRV-Tools `--split-combined-image-sampler` route (glslang + spirv-opt in wasm) | **could not verify** a wasm build; would need an Emscripten build of SPIRV-Tools (no emcc here) | not evaluated | the only way to avoid source-level sampler splitting, but nothing ships it |

Raw-input test for D (`scripts/try-glslang-path.ts`: only `#version 300 es -> 310 es`, because glslang refuses ES < 310 for SPIR-V; then `compile` with client `opengl`+autoMap or `vulkan`+autoMap, then naga `parseSpirv`): the OpenGL-client SPIR-V is rejected by naga (`UnsupportedBuiltIn(5)`, `UnsupportedExecutionMode(8)`, combined samplers); the Vulkan client rejects loose uniforms (`non-opaque uniforms outside a block`), and the bump to 310 itself breaks three code (`'average' : function name is redeclaration of existing name`). No complete vertex+fragment pair passed.

### What naga's GLSL frontend actually needs (all verified by experiment, `scripts/try.ts`, `target/release/n`)

| GLSL ES 3.00 input from three | naga result | glue (implemented in `glue/es300-to-vulkan.ts` unless noted) |
|---|---|---|
| `#version 300 es` | `InvalidVersion(300)`, `InvalidProfile("es")` | emit `#version 450 core` |
| `#ifdef`, `#if`, macros, `__VERSION__`, `GL_ES` | naga's own pp-rs handles them, but declaration rewriting needs *post-preprocessor* text (three declares uniforms inside `#if`) | run pp-rs ourselves first (exported from the wasm as `preprocess`, returns tokens + original line), rewrite tokens, hand flat text to naga; `__VERSION__`=300 and `GL_ES`=1 defined by us |
| loose `uniform T x;` | `uniform/buffer blocks require layout(binding=X)` | collect all loose uniforms of both stages into one `layout(set=0,binding=0) uniform Uniforms {...}` with identical content in both stages (one buffer, one name-to-offset table) |
| `uniform bool b` | validation: NonHostShareable | store as `int`, uses become `(b != 0)` |
| `float/int/vec2 arr[N]` uniforms | accepted by naga; Chromium 159 also accepts (has `uniform_buffer_standard_layout`), other engines unverified | padded to `vec4[N]` + `.x/.xy` at use sites, for a portable std140-like layout (implemented, browser-valid) |
| `sampler2D x` (combined) | `UnknownType("sampler2D")` | `texture2D x_tex` + `sampler x_smp` (`samplerShadow` for `*Shadow`), uses become `sampler2D(x_tex, x_smp)`, `texelFetch/textureSize` get bare `x_tex`; bindings group 1, texture=2i, sampler=2i+1 |
| `sampler2D` function parameters (three: `getShadow`, `bicubic`, `getLightProbeGridIrradiance`) | not supported as a type | params expanded to `texture2D p_tex, sampler p_smp`, call args expanded to two args (naga accepts texture+sampler params) |
| arrays of samplers (`directionalShadowMap[N]`) | `InvalidArrayBaseType` | expanded to `name_0..name_{N-1}`; **only constant indices supported** (three unrolls loops before compile, so its own shaders qualify; a user shader indexing with a variable would fail) |
| `precision highp sampler2D;`, qualifiers | `UnknownType` | all `precision` statements and `highp/mediump/lowp` removed |
| `const in vec3 p` parameter | parse error | `const` dropped in parameter lists |
| varyings without `layout(location)` | auto-assigned per declaration order, not stage-consistent | explicit locations by name: vertex outs in order, fragment ins by name; vertex `in` from an engine-supplied name->location table; fragment `out` sequential |
| fragment `in` never written by vertex (three's MeshBasic `vNormal`) | pipeline creation fails in WebGPU ("no corresponding vertex output"); legal in GLSL | turned into a zero-initialised global |
| `attribute mat4 instanceMatrix` | validation: type not allowed as entry-point input | split into 4 `vec4` attributes at consecutive locations, reassembled at use |
| `gl_VertexID` / `gl_InstanceID` | unknown | renamed `gl_VertexIndex` / `gl_InstanceIndex` (note WGSL `vertex_index` ignores base vertex) |
| `gl_PointSize = x;` | `Unsupported builtin value: PointSize` | statement dropped |
| `gl_PointCoord` | `Unsupported builtin value: PointCoord` | **not solvable in glue** |
| `modf` | `Unknown function 'modf'` | polyfill functions injected when mentioned (table `POLYFILLS`; others may exist, not enumerated) |
| derivative / implicit-LOD sampling in non-uniform control flow (three's PCF shadow code) | translates, but Chromium rejects: `'textureSampleCompare' must only be called from uniform control flow` | prepend `diagnostic(off, derivative_uniformity);` to the WGSL (accepted by Chromium 159) |
| `layout(std140) uniform Name {...}` user UBOs | needs `set/binding` | rewritten to `layout(std140,set=2,binding=k)` |
| `discard`, `dFdx/dFdy/fwidth`, `texelFetch`, `textureSize`, `textureLod/Grad/Offset`, `isampler2D`, MRT, structs, uniform struct arrays, loops with uniform bounds, `gl_FrontFacing`, `gl_FragDepth`, `gl_FragCoord` | translate and browser-valid | none |
| clip-space z in [-1,1] (GL) vs [0,1] (WebGPU), `gl_FragCoord` y origin, `gl_FragCoord.w` | naga does no coordinate-space fix-up for WGSL out | **not implemented**. The usual fix is `gl_Position.z = (gl_Position.z + gl_Position.w) * 0.5` appended to the vertex `main`, and flipping `gl_FragCoord.y` via a viewport uniform. Engine decision; semantics also differ for user shaders that compute their own `gl_Position` |
| `#version 100` (RawShaderMaterial without `glslVersion`), `#extension`, `invariant`, transform feedback, integer-vs-float varying rules | not handled / not tested | `#extension` and `#pragma` tokens are dropped by the preprocessor wrapper; ES 1.00 would need `attribute/varying/gl_FragColor/texture2D` remapping (not implemented, not tested) |

### Reflection (what the engine gets)

The wasm `translate` returns JSON next to the WGSL, and `glue/translate.ts` merges it with the glue's plan:
- `uniforms[]`: name, GLSL type, array length, **byte offset in the single group-0/binding-0 uniform buffer** (taken from naga's struct member offsets), which stage(s) use it, and a note when the glue changed representation (bool as i32, padded arrays). Verified e.g. `uLights@64, uColors@192, uMats@240, uWeights@368, uKey@496` for `hard/uniform_arrays_structs`.
- `samplers[]`: name, GLSL type, group 1, texture binding 2i, sampler binding 2i+1.
- per-stage `io.inputs/outputs` with locations and builtins, and `globals[]` with the naga type tree (struct members, offsets, strides).
- Unused globals are dropped (`naga::compact`), so per-stage bind group layouts can be derived from the module; the uniform struct itself keeps all members of the union (WebGL also reports only active uniforms; the glue's `usedIn` gives the same information).
Stock `naga-wasm` (B) offers none of this for WGSL output.

### Error quality (`scripts/error-quality.ts`, `out/error-quality.json`)

| input | naga path | glslang-wasm `check()` on the original ES 3.00 source |
|---|---|---|
| syntax error, line 5 | line 5, `Expected Comma or RightParen, found FloatConstant(Float { value: 1.0, width: 32 })` (Rust Debug formatting) | line 5 col 35, `syntax error, unexpected FLOATCONSTANT, expecting RIGHT_PAREN or COMMA` |
| `float f = vec3` (line 6) | validation error, **reported at line 4** (function start): `The type of [4] doesn't match the type stored in [5]` | line 6 col 9, `cannot convert from 'temp highp 3-component vector of float' to 'temp highp float'` |
| undeclared identifier (line 7) | line 7 `Unknown variable: undefined_name`; **the line-6 error was not reported** | all four errors, correct lines |

Line mapping works because the glue emits one output line per source line chunk and keeps an output-line to original-line table (`lineMap`); parse errors map correctly, validator errors only point at the enclosing function, and columns are relative to the rewritten text (unreliable). Messages are developer-grade, not user-grade; glslang's are clearly better.
Suggestion: on a translation failure only, lazily fetch glslang-wasm (~490 KB brotli) purely to produce diagnostics. Not implemented here.

## Recommendation

**Adopt candidate A** (our own thin wasm wrapper around the naga crate, `glsl-in` + `wgsl-out` only, with `pp-rs` for preprocessing) as the lazy chunk, written/ported glue included. Why: smallest (about 270 KB brotli for the wasm, 4 KB for the glue), fastest (15 ms for the full MeshStandardMaterial pair, ~1 ms for typical user shaders), actively maintained upstream (wgpu), permissive license, and it is the only option I got to produce browser-valid WGSL for three's real standard-material program. Do not use the stock `naga-wasm` npm package as the product (2 MB, no reflection or preprocessor), though it is a fine cross-check. Do not use glslang+SPIR-V as the translator.

Glue the engine must own (all prototyped in `glue/`; port to Odin or keep as TS in the chunk; the engine rules say no Rust in core, but this chunk is separate):
1. Preprocessor (pp-rs, exposed by the wrapper) and `#version`/precision/extension handling.
2. Cross-stage planning: union uniform block (one buffer layout shared by vs and fs), varying locations by name, attribute locations from the engine's table, MRT output locations, fragment inputs missing in the vertex stage.
3. Sampler splitting (globals, function params and call sites, constant-indexed sampler arrays) and binding assignment (groups: 0 uniforms, 1 textures/samplers, 2 user UBOs).
4. Type fix-ups: bool uniforms, small-array padding, `mat` attributes, `gl_VertexID/InstanceID`, `gl_PointSize`, builtin polyfills, `diagnostic(off, derivative_uniformity)`.
5. Reflection merge (uniform name to offset/type, sampler bindings, attributes) feeding the RHI's bind-group layouts and `uniforms[name].value` upload code.
6. Not yet done and needed: clip-space z and `gl_FragCoord` conventions, ES 1.00 shaders, translation cache keyed by final source (the 15 ms is per program; three's own `customProgramCacheKey` semantics apply), error remap and nicer messages.

Main risks:
- **The glue is a token-level rewriter, not a GLSL compiler.** It ignores scoping (a local variable named like a uniform or sampler would be rewritten), dynamic indexing of sampler arrays, struct uniforms containing bools or small arrays, multi-declarator quirks and exotic user code. Needs a real GLSL ES grammar (or a hardened tokenizer + scope tracking) before shipping, and a fuzz corpus of real-world ShaderMaterials (shadertoy-style, three examples, postprocessing passes), which was out of scope here.
- naga's GLSL frontend is explicitly secondary in wgpu (Vulkan-flavoured subset); missing builtins surface one at a time (`modf`, `gl_PointCoord` so far). Expect a long tail of polyfills. The type checker is weaker than glslang (missed `float f = vec3`).
- WGSL semantic gaps no translator fixes: non-uniform-control-flow derivatives (we switch the diagnostic off, results as undefined as in GLSL), z range and y-flip conventions, integer overflow/division rules, `discard` implemented as demote in WGSL, no point size, no sampler arrays with dynamic indices, no `gl_PointCoord`.
- Uniform array layout portability: relies on our padding; other engines' support for `uniform_buffer_standard_layout` was not checked.
- Only one adapter was tested (Chromium/Dawn/Tint on SwiftShader). Firefox (Naga-based) and Safari (WebKit) WGSL validators were not run; Chromium's Tint accepted everything translated here.
- naga API churn: every naga major (30 now) changes IR/API; pin `=30.0.2` and re-run this corpus on upgrade.
- Two naga-based packages on npm (B, C) are single-maintainer, 0-star projects, so would be vendor risk if used, which is another reason to build our own wrapper.

## Reproduce

```bash
cd <repo root>            # repo root; needs `pnpm install` and `pnpm exec playwright install chromium` done
spikes/s8-glsl-wgsl/setup-rust.sh     # rustup 1.100.0 + wasm32 target into tools/toolchain/rust (gitignored)
spikes/s8-glsl-wgsl/fetch-candidates.sh   # npm pack of naga-wasm@30.2.0 glslang-wasm@1.1.1 @webgpu/glslang@0.0.15 naga-wasi-cli@0.1.0 into work/npm (no scripts run)
spikes/s8-glsl-wgsl/build.sh          # target/wasm32-unknown-unknown/release/naga_glue.wasm
npx tsx spikes/s8-glsl-wgsl/scripts/capture-three.ts        # optional: re-capture corpus/three from real three
npx tsx spikes/s8-glsl-wgsl/scripts/run-corpus.ts           # translate corpus -> out/naga/results.json, out/naga/wgsl/*.wgsl
npx tsx spikes/s8-glsl-wgsl/scripts/validate-browser.ts naga   # real WebGPU verdicts (module + pipeline)
npx tsx spikes/s8-glsl-wgsl/scripts/try-glue-with-other-backends.ts
npx tsx spikes/s8-glsl-wgsl/scripts/validate-browser.ts naga-wasm-npm
npx tsx spikes/s8-glsl-wgsl/scripts/validate-browser.ts 'glslang+naga-spv'
npx tsx spikes/s8-glsl-wgsl/scripts/try-glslang-path.ts     # D without glue
npx tsx spikes/s8-glsl-wgsl/scripts/error-quality.ts
npx tsx spikes/s8-glsl-wgsl/scripts/instantiate-time.ts
spikes/s8-glsl-wgsl/scripts/sizes.sh
# or everything: spikes/s8-glsl-wgsl/run-all.sh
npx tsx spikes/s8-glsl-wgsl/scripts/try.ts <vs.glsl> <fs.glsl> --glsl --wgsl   # inspect one pair
```

## Unverified / not done

- Visual equivalence of any translated shader (explicitly out of scope); no shader was executed to draw pixels.
- Firefox and Safari WGSL acceptance; non-SwiftShader (real GPU) adapters.
- Translation timings inside Chromium (measured in Node/V8 only); network fetch time.
- Tint standalone, shaderc, SPIRV-Cross-to-WGSL, SPIRV-Tools split-combined-image-sampler in wasm: existence not confirmed (see table), not run.
- `@webgpu/glslang` behaviour (probe hung); `naga-wasi-cli` not executed.
- GLSL ES 1.00 shaders (RawShaderMaterial without `glslVersion`), `#extension`-dependent code, WebGL1-style `texture2D` without three's prefix.
- The 4 `glslang+naga-spv` failures (standard, depth, onBeforeCompile, texelFetch) were not root-caused beyond the messages in `out/glslang+naga-spv/results.json`.
- GitHub "stars/active" figures come from the unauthenticated GitHub API on 2026-11-17; maintenance judgement beyond that is mine.
