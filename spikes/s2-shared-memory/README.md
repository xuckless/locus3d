# Spikes S2, S3, S5: shared memory, two instances, memory growth

Throwaway Phase 0 experiment. One Odin module (`src/`) is instantiated in a Worker and on the main thread over one `WebAssembly.Memory({shared: true})` created on main. `check.ts` runs every scenario in Chromium with a real module Worker, served cross-origin isolated by `server.ts` (COOP `same-origin`, COEP `require-corp`).

```
./spikes/s2-shared-memory/build.sh                          # dist/spike-{debug,speed}.wasm + dist/memory.json
pnpm exec tsx spikes/s2-shared-memory/check.ts [scenario]   # exits 1 on any failed check; ~2.5 min for all runs
pnpm exec tsx spikes/s2-shared-memory/s5-node-probe.ts      # Linux VmSize/RSS by memory maximum (Node/V8)
```

Last full run: `dist/check-output.txt` (Playwright Chromium 1255 full build, Linux x86_64, `swiftshader` profile from `tests/visual/config.ts`). All checks pass and both negative controls reproduce their hazard. Chrome-only: Firefox and Safari were not run.

## Verdicts

| Spike | Verdict |
|---|---|
| **S2** shared memory, instantiated in a Worker | **Works.** Main writes floats through a `Float32Array` over the SAB, the worker's wasm reads them and writes results, and main reads them back exactly. |
| **S3** two instances, one memory | **Works with constraints.** It is correct only if the rules below are followed. The stock Odin runtime does not tolerate it as-is: its default heap and its package-level `@(thread_local)` both break across instances (details below). |
| **S5** memory growth | **Decided: (a), a large reserved maximum with stable addresses and no view re-creation in shared mode.** The non-shared fallback needs `toResizableBuffer()` or an epoch re-bind. See the S5 section. |

## Exact build flags

```
odin build src -target:js_wasm32 -no-entry-point -target-features:atomics,bulk-memory \
  -extra-linker-flags:"--import-memory --shared-memory --initial-memory=16777216 --max-memory=268435456 \
    --export=__stack_pointer --export=__wasm_init_tls --export=__tls_base --export=__tls_size --export=__tls_align" \
  {-debug -o:none | -o:speed}
```

- **Target: `js_wasm32`.** `freestanding_wasm32` also links with these flags (verified). `js_wasm32` is still the one to use: it is the engine's target (S1 needs `vendor:wgpu`), and its runtime imports `odin_env` (write, trap, sin, cos, rand_bytes, ...). Odin's own `odin.js` touches `window`, so it cannot load in a Worker. `web/runtime.js` provides a small explicit import table and fails loudly if the module asks for anything it does not provide.
- `-target-features:atomics,bulk-memory` is required. Without it, wasm-ld fails with: `--shared-memory is disallowed by ... because it was not compiled with 'atomics' or 'bulk-memory' features`.
- Odin already passes `--stack-first -z stack-size=1048576` (see `-print-linker-flags`). The worker's stack is therefore `[0, 1 MiB)`, and an overflow traps at negative addresses instead of corrupting data.
- With `--shared-memory`, wasm-ld turns data segments into passive segments and emits a `__wasm_init_memory` start function. That function claims a flag with an atomic cmpxchg, so only the first instance copies `.data` and zeroes `.bss`. Later instances skip to `data.drop`. Verified: worker-written `.data`/`.bss` sentinels survive the second instantiation.
- The `--export=` flags are needed because `__stack_pointer` and `__tls_base` are plain internal mutable globals, initialised to constants (stack top 1048576, TLS base 0). They are not imports, so the only way to move them is to export them and set them from JS.

## Rules the real engine must follow

1. **Instantiate in order.** The worker instance goes first and is fully instantiated before main instantiates. If an instance hits `__wasm_init_memory` while another instance is still initialising, it executes `memory.atomic.wait32`, and on the main thread that traps.
2. **One-time engine init runs once, in the worker** (`engine_init`). Never call Odin's `_start` or `@(init)` procedures from the main instance; they would re-run runtime initialisation over shared state. Build with `-no-entry-point`.
3. **Each extra instance gets its own stack and TLS block before its first call:** `exports.__stack_pointer.value = top; exports.__wasm_init_tls(block)`. Both regions are static, aligned `.bss` arrays reserved in Odin. The worker reports their addresses (`abi_*` exports), so JS never computes one. The negative control shows why this matters. With the main instance left on the linker default (the worker's stack top), the debug build killed the worker with `RuntimeError: memory access out of bounds` in `scene_tick`, and the speed build returned garbage hits (index 1055275390).
4. **Do not rely on package-level `@(thread_local)` on wasm.** Odin dev-2026-11 emits package-level `@(thread_local)` globals as ordinary globals on `js_wasm32`/`freestanding_wasm32`: the LLVM IR has no `thread_local`, while `linux_amd64` has it. The check confirms that both instances share one counter. Only proc-local `@(thread_local)` statics are real wasm TLS. This includes the runtime's `global_default_temp_allocator_data`, so **`context.temp_allocator` is shared, unlocked state across instances.** The engine should not use it in either instance, and should pass per-instance state explicitly rather than through TLS.
5. **The main instance never allocates from the default heap.** Odin's default wasm allocator (an emmalloc port) is one global heap guarded by an atomics mutex:
   - Its `lock_slow` calls `memory.atomic.wait32`, which traps on the main thread (`RuntimeError: Atomics.wait cannot be called in this context`, reproduced).
   - Its `unlock_slow` loops `notify(addr, 1)` until it has woken at least one waiter. A thread that took the lock in the `Waiting` state, with nobody actually waiting, spins forever.
   - Reproduced in every alloc run: the worker livelocked inside the allocator (no progress, never returns), and in some runs the main thread hung too (page frozen, killed by the harness).
   - Main-instance entry points must be `"contextless"` and use only their stack, the static regions given to them, and engine data they read.
   - Worker-only allocation is fine. The `unlock_slow` livelock also looks reachable between two Workers (relevant to the Phase 8 job system), but that is unverified: it is inferred from reading the code, not tested. Either patch it or use per-thread arenas.
6. **"Read-only" for the main instance means:**
   - no stores to engine memory except its own out-param slot and its own stack/TLS;
   - no allocation;
   - no `memory.grow`;
   - no `memory.atomic.wait`;
   - every read of data the worker mutates goes through a published snapshot.
   The spike uses double-buffered world matrices with a per-buffer seqlock, and the query retries if `seq` changed or was odd.
   - Measured: ~1.3% of debug-build queries (1174 of 93503) and ~2.3% of speed-build queries overlapped a worker write and were retried. There were 0 wrong answers over 93503 (debug) and 5845 (speed) queries, against an independent f64 oracle, while the worker ticked 4096 objects concurrently.
   - The unsynchronized control produced 1 detectably wrong answer in one earlier run and 0 in the final run. Torn reads happen at the measured overlap rate, but they rarely change a nearest-hit answer in this scene, so end-to-end tear damage was demonstrated only weakly. The rule does not depend on that demonstration.
7. **Wake signal.** The worker sleeps in `memory.atomic.wait32` on a control word (verified asleep: no ticks for 150 ms), and main wakes it with `Atomics.notify`.
   - Main can never block: `Atomics.wait` throws `TypeError` there, and wasm `wait32` traps.
   - Main can await the worker with `Atomics.waitAsync` (verified, resolves `async`).
   - Median wake-to-next-tick is 0.44 ms (speed, tick 0.41 ms) and 2.0 ms (debug, tick 2.0 ms), so the wake cost itself is well under one tick.

## S5: memory growth

Measured (Chromium unless noted):

- **Shared memory:**
  - Views created before a worker-side `memory.grow` stay valid and coherent forever. The old SAB keeps its old `byteLength` and is never detached.
  - `memory.buffer` on main returns a *new* SAB object with the new length. The grown range is reachable only through that new buffer, and through the main instance, which reads it without trapping.
- **`memory.toResizableBuffer()`** exists in this Chromium, for shared and non-shared memories:
  - On shared memory it returns one growable SAB, and a length-tracking view created once follows a grow done by the worker instance.
  - On non-shared memory, fixed views survive `grow` and tracking views follow it.
- **Non-shared memory (the S7 fallback):** `grow` detaches every existing view (length becomes 0).
- **Cost of a large maximum on 64-bit V8 is nil:**
  - Every wasm32 memory reserves 10 GiB of virtual address space whatever its `maximum` (Node 22 / V8 12.4, `s5-node-probe.ts`: +10240 MiB VmSize for maximum 256 MiB, 1 GiB and 4 GiB, shared or not).
  - Chromium created 64 simultaneous shared memories with a 4 GiB maximum without failing, and creation takes under 0.2 ms at any maximum.
  - RSS appears only when pages are touched: growing by 256 MiB added 0 RSS, and touching every page added 256 MiB.
  - Grow +64 MiB takes 0.5 ms; touching it takes ~15 ms.

**Recommendation: (a).**
- Create the shared memory once with a large `maximum`. Start at 1 GiB, and on a creation `RangeError` retry with smaller values (512, then 256 MiB).
- Grow lazily from the worker.
- Engine pools are chunks at addresses that never move (never realloc a pool).
- A facade binds its views when its slot is allocated, against the `memory.buffer` read at that moment. In shared mode it never re-binds, because shared buffers never detach. No growth epoch or per-access check is needed on the hot path.
- (b)'s epoch re-creation solves a problem shared memory does not have. Its only real use is the non-shared fallback. There, prefer `toResizableBuffer()` (one buffer, views survive). If that is unavailable, either create the fallback memory at full size up front (non-shared initial=maximum=1 GiB cost 0 RSS on Linux), or re-bind views on a growth epoch that lives only in the fallback path.

## Risks not closed

- **32-bit and mobile address space: unverified.** On 32-bit V8 builds, or on engines that do not reserve guard regions, a shared memory may reserve its whole `maximum` up front and fail on a 1 GiB request. The descending-maximum fallback is the mitigation, but it is untested. iOS/Safari limits on shared memory size are unverified.
- **Windows commit charge for a full-size non-shared fallback memory: unverified.**
- **Firefox and Safari were not run.** That covers shared-memory instantiation in a Worker, `toResizableBuffer` support, and main-thread `wait32` trapping.
- **Playwright's default `chrome-headless-shell` (1255) crashes the renderer** (`Received signal 11 SEGV_ACCERR`) on *any* wasm out-of-bounds access, shared or not. A minimal hand-written module reproduces it, with or without the sandbox flags. The full Chromium build in the same Playwright version throws `RuntimeError: memory access out of bounds` instead. `check.ts` therefore launches with `channel: 'chromium'`, and its `oob` scenario verifies clean traps on both threads.
  - This is an environment issue, not an architecture one. It does affect `tests/visual`, which uses headless-shell: an engine OOB bug would show up there as "Target crashed". Not changed here, because it is outside this spike's scope.
- **The seqlock reader relies on plain loads not sinking below the second `seq` load.** It held in testing (0 mismatches), but the spike emits no explicit acquire fence before that load. The real snapshot protocol (S6) should use one, or a double buffer whose index is handed over explicitly.
- **Static per-instance regions have no guard page.** A main-instance stack overflow (256 KiB) corrupts the `.bss` below it silently. Size it generously, or place it in its own grown pages with an unused page below.
- **The Odin quirks** (package-level `@(thread_local)` dropped on wasm, and the `unlock_slow` livelock) are worth reporting upstream. Their cause in the compiler source was not investigated.
