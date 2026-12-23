# Spike: script hosts

One WIT file, two hosts, both hot reloading in a headless Bevy 0.20.1 app. **The design works.** The measurements do not support the claim that Lumen compiles fastest, and they argue against Lumen as the engine to ship first (see Recommendation).

## What is here

| Path | What |
|---|---|
| `wit/locus-script.wit` | The interface: query, get/set transform, bulk read/write, spawn, despawn, log; exports `tick(dt)` |
| `host/` | The Bevy plugin, the Lumen host (`js.rs`), the Wasmtime host (`wasm.rs`), and one ECS implementation both call (`ecs.rs`) |
| `script-sdk/` | What a Rust script links against. A script is one `.rs` file; the host generates its package |
| `scripts/` | `mover.ts`, `drift.rs`; `measure/` holds the same small script four ways |
| `types/` | Generates `.d.ts` from the WIT with `jco guest-types`, and type-checks the scripts |
| `bench/` | Lumen, QuickJS and JavaScriptCore on one 1,101-line script |
| `wasvy-probe/` | The cost of one tick through wasvy |

## Run

```
export CARGO_BUILD_JOBS=8
cargo run --release -- scripts/mover.ts scripts/drift.rs    # edit either file while it runs
cargo test --release -p locus-scripting
cd types && npm install --ignore-scripts && npm run types && npm run check

# By hand, on a quiet machine
cargo run --profile measure -p js-bench -- 7
cargo run --profile measure -p locus-scripting --example measure -- scripts/measure/*
PKG_CONFIG_PATH=$PWD/wasvy-probe/pkgconfig cargo run --profile measure -p wasvy-probe
```

Rust scripts need the `wasm32-unknown-unknown` target. The bench links Fedora's `/usr/lib64/libjavascriptcoregtk-6.0.so.1`.

## What works (run and seen)

- **Reload.** Editing a TypeScript or Rust file changes behaviour; the entities and their positions stay. In a live run, a TypeScript edit was running in under 0.1 s and a small Rust edit in about 0.6 s. The script's own variables start again.
- **Failure.** 11 broken TypeScript and 5 broken Rust edits are in the test table: syntax and type errors, missing export, throw, rejected promise, stack overflow, panic, out of bounds. The engine kept running each time and the script recovered on the next good edit. A version that never starts leaves the old one running; one that fails inside `tick` stops until edited.
- **Parity.** The same tour of every function and every error gives the same log in both languages. Another test fails if a WIT function has no JavaScript binding.
- **TypeScript.** Types are blanked in place by `swc_ts_fast_strip` (about 0.7 ms for 1,101 lines), so lines need no source map. Lumen's own stripper is only reachable through its Node layer. `enum` and other syntax that needs code generation is rejected. The engine strips types and does not check them.

Where errors point:

| Error | TypeScript on Lumen | Rust on Wasmtime |
|---|---|---|
| Compile | file, line, column | file, line, column |
| Top-level code | file, line | n/a |
| Inside `tick` | file and **function name only** | file, line, column |

Lumen records function names, not lines, for errors inside functions (its source says so; upstream issue #1079 is related). QuickJS gave line and column for the same kind of error in a one-off check.

## JavaScript engines

**Conditions.** i7-14700F, Fedora 44, 23 December 2026. All three embedded in one Rust binary; fat LTO, one codegen unit, system allocator. Each engine ran in its own process, round robin, 7 rounds, median shown. Load average was 0.9 at the start and about 4 at the end, with no other heavy build. Lumen v0.1.12, rquickjs 0.15.0, WebKitGTK 2.54.3's JavaScriptCore (a prebuilt library). The script is three.js's MathUtils, Quaternion and Vector3 plus enemy steering code. The host is a plain array, not Bevy. All engines ended with the same checksum.

| Median | Lumen | JavaScriptCore | QuickJS | Lumen, no JIT | JSC, no JIT |
|---|---|---|---|---|---|
| Cold: create + evaluate + first tick, ms | 2.84 | 6.83 | **1.29** | 2.00 | 4.77 |
| Warm: create, ms | 0.16 | 0.30 | **0.08** | 0.15 | 0.24 |
| Warm: evaluate, ms | 0.65 | **0.57** | 0.87 | 0.61 | 0.57 |
| Warm: evaluate + first tick, ms | 1.48 | **0.87** | 0.92 | 1.04 | 0.87 |
| Tick, 10,000 entities, bulk calls, ms | 23.1 | **1.33** | 25.4 | 92.8 | 18.5 |
| Tick, 10,000 entities, two calls each, ms | 39.5 | 43.7 | **37.3** | 106.9 | 64.0 |
| Private memory after start, MiB | 6.6 | 16.1 | **1.6** | 5.5 | 13.2 |

- Lumen was fastest at none of these. It evaluates source faster than QuickJS, then loses that on the first tick, because it compiles functions when they are first called. All engines start in a few milliseconds, so compile time should not decide this.
- With its JIT, Lumen matches QuickJS, which has none. JavaScriptCore is about 17 times faster on bulk work.
- **Without a JIT, Lumen is 3.7 times slower than QuickJS on bulk work.** That is the expected Android and iOS case.
- The "two calls each" row mostly measures passing objects. JavaScriptCore's C API is slow at that, so it says little about the engine.
- 10,000 is a stress figure. At 23 ms the tick alone exceeds a 16.7 ms frame; 1,000 such enemies would take roughly 2 ms.
- After these runs the array-splitting line in `bench/src/world.rs` was tidied and the code formatted; the table was not taken again.

**Bun** was not compared: it cannot be embedded in a Rust program, so its process start is a different thing. Its engine is a fork of JavaScriptCore, so the column above is the nearest fair stand-in, not a measurement of Bun.

## Wasm: build on Wasmtime directly, not on wasvy

A small "add dt to z" script, 10,000 enemies, whole Bevy update. The first four rows are from the quiet session (3 runs each); the wasvy row is not strictly comparable, see below.

| | Update median |
|---|---|
| Rust, bulk calls | 0.13 to 0.18 ms |
| Rust, two calls per entity | 1.1 ms |
| TypeScript on Lumen, bulk calls | 0.45 to 2.2 ms |
| TypeScript on Lumen, two calls per entity | 16 to 18 ms |
| wasvy 0.0.11, JSON per component | 76 ms (111 to 122 ms in later runs with load average 42) |

Reasons against wasvy:

1. **JSON per component is not acceptable per tick**: about 70 times our per-entity calls, on a busier machine. The codec can be replaced, but it still crosses once per component.
2. **It makes a new store and instance for every system run** (`Runner::new` in `wasvy_wasm/src/system.rs`), so a script cannot keep state between ticks.
3. **A guest trap took the whole app down** in the probe: wasvy returns it as a system error, and Bevy's default handler panics. An app can install another handler.
4. Its interface is wasvy's own, so the TypeScript host would need a second one.
5. It brought in `bevy_remote`, `bevy_dev_tools` and `bevy_audio`, which is why the probe needs an ALSA stand-in file to build here.

Worth copying from wasvy: declaring queries up front, which would let scripts run in parallel. Our host takes the whole world, so scripts run one after another.

## Other platforms: from documentation, NOT TESTED

| | Lumen | QuickJS (rquickjs) | JavaScriptCore | Wasmtime 52 |
|---|---|---|---|---|
| Windows x64 | JIT; releases are published | Bindings shipped and tested upstream; MSVC marked experimental | Would need our own WebKit build | Tier 1 (MSVC) |
| Android arm64 | `build.rs` enables the JIT only for Linux, macOS and Windows, so bytecode only; no Android support is stated | No bindings shipped; needs the `bindgen` feature | Would need our own build | Tier 3, "not production ready" |
| iOS (no JIT) | Bytecode only; no iOS support is stated | Interpreter, so nothing to forbid; needs `bindgen` | The system framework exists; I believe it runs without JIT inside apps | Tier 3; use the Pulley interpreter, slower than native |

Rust scripts are compiled on the developer's machine. A shipped game should carry precompiled components (Pulley bytecode on iOS), not the compiler.

## Recommendation

1. **Keep the design**: one WIT, generated types, two hosts, bulk calls for anything touching many entities.
2. **Use QuickJS through rquickjs as the first JavaScript engine, and keep Lumen as a candidate.** It equals Lumen's JIT here, is about four times faster than Lumen without one, uses a quarter of the memory, reports lines, and is mature and MIT. This changes a decision in `AGENTS.md`, so it is the owner's call. The QuickJS host itself is not built; only `host/src/js.rs` should need replacing.
3. **Not JavaScriptCore for now**, although it is much the fastest per tick: it is partly LGPL, which the repo's licence rule excludes, the library is about 35 MB, and we would build it ourselves for Windows and Android.
4. **Put heavy per-entity work in Rust components.**
5. Look at Lumen again when it reports lines inside functions and its bytecode tier is near QuickJS.

## Risks

- **Lumen is under six months old** (repository created 5 July 2026): one main author, only LLM-written contributions accepted, several releases a week, 65 open issues labelled bug on the day of the spike. It is pinned by commit.
- **Lumen does not sandbox.** This host enables only the engine, with no file, network or timer functions, but its JIT is unsafe code. Trusted scripts only.
- **Lumen panics** are caught in `js.rs`, but no test triggers one, and a panic crossing JIT-compiled code may abort the process.
- **An endless loop hangs the engine in both hosts.** Not handled. Wasmtime has epoch interruption and Lumen an interrupt flag; one is needed before real use.
- A reload drops script variables. State that must survive belongs in components.
- Sources are compared whole every update. The real engine should use Bevy's asset watcher.
- Only `Transform` can be read and written. Other components need generated records or a reflection path, which is the largest open design question.

## Licences

`bench/script.js` contains three.js r187 code (MIT, notice in the file). `wasvy-probe/guest/wit/deps` is copied from wasvy_interface 0.0.11 (MIT or Apache-2.0). Add both to `THIRD_PARTY_NOTICES.md` if they stay; this spike did not touch files outside its folder.
