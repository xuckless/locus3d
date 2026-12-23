# Spike: script hosts

One WIT file, two hosts, both hot reloading in a headless Bevy 0.20.1 app. **The design works, and V8 is the JavaScript engine.** The V8 host passes every test the Lumen host passed, and an endless loop in either language now ends with an error.

## What is here

| Path | What |
|---|---|
| `wit/locus-script.wit` | The interface: query, get/set transform, bulk read/write, spawn, despawn, log; exports `tick(dt)` |
| `host/` | The Bevy plugin, the V8 host (`js.rs`), the Wasmtime host (`wasm.rs`), one ECS implementation both call (`ecs.rs`), and the watchdog both use (`watchdog.rs`). The Lumen host is in git history, commit 0d7c936 |
| `script-sdk/` | What a Rust script links against. A script is one `.rs` file; the host generates its package |
| `scripts/` | `mover.ts`, `drift.rs`; `measure/` holds the same small script four ways |
| `types/` | Generates `.d.ts` from the WIT with `jco guest-types`, and type-checks the scripts |
| `bench/` | V8, Lumen, QuickJS and JavaScriptCore on one 1,101-line script; `examples/differences.rs` compares their answers, `examples/size.rs` their weight |
| `lumen-issue.md` | A draft enhancement request for Lumen, not posted |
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
cargo run --release -p js-bench --example differences
cargo build --profile measure -p js-bench --example size --no-default-features --features v8    # or lumen, quickjs, or no --features
PKG_CONFIG_PATH=$PWD/wasvy-probe/pkgconfig cargo run --profile measure -p wasvy-probe
```

Rust scripts need the `wasm32-unknown-unknown` target. The first build downloads V8's prebuilt library (about 42 MB) from the v8 crate's GitHub releases. The bench links Fedora's `/usr/lib64/libjavascriptcoregtk-6.0.so.1`.

## What works (run and seen)

- **Reload.** Editing a TypeScript or Rust file changes behaviour; the entities and their positions stay. The script's own variables start again.
- **Failure.** 13 broken TypeScript and 6 broken Rust edits are in the test table: syntax and type errors, missing export, throw, rejected promise, stack overflow, endless loop, panic, out of bounds. The engine kept running each time and the script recovered on the next good edit. A version that never starts leaves the old one running; one that fails inside `tick` stops until edited.
- **Endless loops.** After 2 seconds a watchdog thread ends the script, in `tick` or while a TypeScript file loads. The error names the file and line. V8 is asked through `request_interrupt` and then `terminate_execution`; Wasmtime through its epoch.
- **Parity.** The same tour of every function and every error gives the same log in both languages. Another test fails if a WIT function has no JavaScript binding.
- **TypeScript.** Types are blanked in place by `swc_ts_fast_strip` (about 0.5 ms for 1,101 lines), so lines need no source map. `enum` and other syntax that needs code generation is rejected. The engine strips types and does not check them.

Every error in the test table names the file, line and column in both languages, except a missing `tick` and an import of an unknown module, which name the file. For a stack overflow or an endless loop only the line is certain: the engine notices them wherever it next checks.

## JavaScript engines

**Conditions.** i7-14700F, Fedora 44, 23 December 2026. All embedded in one Rust binary; fat LTO, one codegen unit, system allocator. Each engine ran in its own process, round robin, 7 rounds, median shown. Load average fell from 3.5 to 3.0 (28 threads) with no other heavy build. v8 158.1.0, Lumen v0.1.12, rquickjs 0.15.0, WebKitGTK 2.54.3's JavaScriptCore (a prebuilt library). The script is three.js's MathUtils, Quaternion and Vector3 plus enemy steering code. The host is a plain array, not Bevy. All engines ended with the same checksum.

| Median | V8 | JavaScriptCore | Lumen | QuickJS | V8, no JIT | JSC, no JIT | Lumen, no JIT |
|---|---|---|---|---|---|---|---|
| Cold: create + evaluate + first tick, ms | 5.72 | 7.04 | 3.07 | **1.26** | 5.69 | 4.73 | 2.02 |
| Warm: create, ms | 0.66 | 0.30 | 0.17 | **0.08** | 0.63 | 0.24 | 0.15 |
| Warm: evaluate, ms | **0.55** | 0.56 | 0.66 | 0.84 | 0.56 | 0.57 | 0.61 |
| Warm: evaluate + first tick, ms | 0.89 | **0.87** | 1.50 | 0.90 | 0.89 | 0.88 | 1.04 |
| Tick, 10,000 entities, bulk calls, ms | 1.77 | **1.36** | 22.9 | 25.2 | 15.0 | 18.6 | 92.4 |
| Tick, 10,000 entities, two calls each, ms | **14.4** | 44.0 | 39.6 | 37.9 | 29.2 | 64.6 | 107.8 |
| Private memory after start, MiB | 12.6 | 16.1 | 7.1 | **2.3** | 12.5 | 13.4 | 6.0 |
| Added to a stripped program, MB | 49.6 | not weighed | 7.6 | **1.3** | same as V8 | not weighed | same as Lumen |

- **V8 is 13 times faster than Lumen and 14 times faster than QuickJS on bulk work**, and the fastest of all at passing objects. JavaScriptCore is 1.3 times faster on bulk work.
- **Without a JIT, V8 is still the fastest**: 1.7 times QuickJS on bulk work, 6 times Lumen.
- V8 costs about 50 MB per shipped program (ICU is part of it) and 10 MiB more memory than QuickJS. It starts in 6 ms, once.
- Lumen was fastest at none of these. All engines start in a few milliseconds, so compile time should not decide this.
- JavaScriptCore's C API is slow at passing objects, so its "two calls each" row says little about the engine.
- 10,000 is a stress figure.

**Bun** cannot be embedded in a Rust program. Its engine is a fork of JavaScriptCore, so that column is the nearest stand-in, not a measurement of Bun.

## Wasm: build on Wasmtime directly, not on wasvy

A small "add dt to z" script, 10,000 enemies, whole Bevy update. The first four rows are from the quiet session (3 runs each); the wasvy row is older and not strictly comparable, see below.

| | Update median |
|---|---|
| Rust, bulk calls | 0.13 ms |
| Rust, two calls per entity | 1.1 ms |
| TypeScript on V8, bulk calls | 0.15 to 0.23 ms |
| TypeScript on V8, two calls per entity | 14.3 ms |
| wasvy 0.0.11, JSON per component | 76 ms (111 to 122 ms in later runs with load average 42) |

Reasons against wasvy:

1. **JSON per component is not acceptable per tick**: about 70 times our per-entity calls, on a busier machine. The codec can be replaced, but it still crosses once per component.
2. **It makes a new store and instance for every system run** (`Runner::new` in `wasvy_wasm/src/system.rs`), so a script cannot keep state between ticks.
3. **A guest trap took the whole app down** in the probe: wasvy returns it as a system error, and Bevy's default handler panics. An app can install another handler.
4. Its interface is wasvy's own, so the TypeScript host would need a second one.
5. It brought in `bevy_remote`, `bevy_dev_tools` and `bevy_audio`, which is why the probe needs an ALSA stand-in file to build here.

Worth copying from wasvy: declaring queries up front, which would let scripts run in parallel. Our host takes the whole world, so scripts run one after another.

## Other platforms: from documentation and sources, NOT TESTED

| | V8 (v8 crate 158.1.0) | QuickJS (rquickjs) | Wasmtime 52 |
|---|---|---|---|
| Windows x64 | Prebuilt library published (MSVC) | Bindings shipped; MSVC marked experimental | Tier 1 (MSVC) |
| macOS | Prebuilt, x64 and arm64 | Bindings shipped | Tier 1 |
| Android arm64 | **No prebuilt library.** Build V8 from source: the crate's script still has the Android path, CI for it was removed in August 2024, issue #1895 reports it broken, and PR #2086 to restore it is open. The other published builds found are stale | No bindings shipped; needs the `bindgen` feature | Tier 3, "not production ready" |
| iOS | Prebuilt without JIT and without WebAssembly | Interpreter; needs `bindgen` | Tier 3; use the Pulley interpreter, slower than native |

Also in V8's crate, read but not tried: a heap limit (`CreateParams::heap_limits` with `add_near_heap_limit_callback`; without the callback V8 aborts the process at the limit) and startup snapshots (`Isolate::snapshot_creator`, `create_blob`; native functions must be listed as external references).

Rust scripts are compiled on the developer's machine. A shipped game should carry precompiled components (Pulley bytecode on iOS), not the compiler.

## One engine or two

**One engine, V8, everywhere it can be built.** Two behind one trait (QuickJS on mobile) would be little code and a trap in behaviour. `examples/differences.rs` asks 33 questions; V8, QuickJS and Lumen agree on 14. What matters for a game:

- **`Math.sin`, `cos`, `tan`, `atan`, `atan2`, `exp`, `log` and `hypot` differ in their bits.** QuickJS gives the same bits as Lumen, which calls the platform's C library, so its results may even differ between platforms; V8 is believed to carry its own functions, which was not checked. A replay or a lockstep game would diverge between desktop and mobile.
- `Intl`, `Temporal` and `WebAssembly` are missing in QuickJS, and `toLocaleString` prints other text.
- Error messages and stack formats differ, and recursion runs out earlier.

The adapters are small: the bench has 189 lines for V8 and 86 for QuickJS for five functions, and the host's V8 binding is one table row and one short function per WIT function. If Android has to fall back to QuickJS, that is feasible, but scripts must then be tested on both. The next step for less code is to generate those functions from the WIT, not to add a trait.

## Recommendation

1. **Keep the design**: one WIT, generated types, two hosts, bulk calls for anything touching many entities.
2. **V8 through the v8 crate is the JavaScript engine.** This replaces Lumen in `AGENTS.md`'s scripting decision.
3. **Prove V8 on Android early**, before mobile work depends on it: build it once from source, or help PR #2086. QuickJS is the fallback.
4. **Not JavaScriptCore**, for the licence (below) and because we would build it ourselves for Windows and Android.
5. **Put heavy per-entity work in Rust components**, or use the bulk calls.

## What the LGPL part of JavaScriptCore asks

Read from the licence texts; not legal advice. Fedora lists the package as LGPL-2.1-only, LGPL-2.1-or-later, BSD and others; the bundled `COPYING.LIB` is the older Library GPL 2.0. A closed-source game that links the library dynamically keeps its own licence, but section 6 of LGPL 2.1 asks it to:

- say prominently that the library is used and under which licence, include the licence text, and show the library's copyright notice where the game shows its own;
- allow customers to modify the game for their own use, and to reverse engineer it to debug such changes;
- let a changed, compatible version of the library take the place of the original. 6(b) counts a shared library that is **already on the user's computer**; a game that ships its own copy also distributes the library itself, and section 4 then asks for the library's complete source, with our changes, alongside or from the same place.

Stores and consoles that forbid replacing a library or reverse engineering conflict with this. V8 is BSD-3-Clause and asks only for its notices.

## Risks

- **V8's prebuilt library comes from GitHub at build time.** For offline or repeatable builds, mirror it and set `RUSTY_V8_MIRROR` or `RUSTY_V8_ARCHIVE`.
- **Neither host is proven as a sandbox.** Scripts get no file, network or timer functions, but one that uses up memory ends the process: no memory limit is set in either host.
- **A Rust panic inside a function called from V8 probably aborts the process**, since it would have to cross C++ code. Not tested.
- The watchdog counts wall-clock time, so a very slow machine or a debugger stop can end a healthy script.
- A script that waits for a promise between ticks gets no timers; only promises that settle within a call are run and reported.
- A reload drops script variables. State that must survive belongs in components.
- Sources are compared whole every update. The real engine should use Bevy's asset watcher.
- Only `Transform` can be read and written. Other components need generated records or a reflection path, which is the largest open design question.

## Licences

`bench/script.js` contains three.js r187 code (MIT, notice in the file). `wasvy-probe/guest/wit/deps` is copied from wasvy_interface 0.0.11 (MIT or Apache-2.0). V8 (BSD-3-Clause) and the v8 crate (MIT) need their notices in shipped games, with those of the ICU data built into V8. Add both copies to `THIRD_PARTY_NOTICES.md` if they stay; this spike did not touch files outside its folder.
