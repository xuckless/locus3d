# bench/

Benchmarks of locus3d against Three.js. Run manually before releases, not in CI. Results are committed under `results/` as evidence for design decisions.

- `pnpm bench` (`run.ts`, page in `page/`, tables in `cases.ts`): S4 facade write path. 100k meshes whose positions all change every frame, for each write pattern (`position.x = v`, `position.set(...)`, `position.x += d`) and library (locus3d worker-shared and main-single, three@0.187.0 WebGPURenderer and WebGLRenderer). Measures main-thread ms for the writes, for `render()` (locus3d: the commit) and in total, `render()` alone in frames without writes (idle), JS heap per object (heap after the run minus heap before any object, after GC), the rAF interval, locus3d engine-thread CPU ms per frame, JS heap after GC, PSS of the whole browser process tree (Linux `/proc`), and engine memory. Runs on the real GPU (`gpu` profile from `tests/visual/config.ts`); main-thread numbers are the point. Each case gets a fresh browser. Requires a release engine build (`pnpm bench` builds it).
- `pnpm bench:write` (`write-path.ts`): the same write patterns in node without a GPU, locus3d `Object3D`s bound to fake engine memory and committed by the real `FrameCommit`, vs three's `Object3D` with `updateMatrixWorld()`: writes, commit, idle commit and heap per object; cheap enough for 1M objects (`--objects=1000000`).
- `pnpm bench:s9` (`s9-precision.ts`): S9 evidence in node: the same user code against three, the locus3d facade (`Real` storage), and an f32-stored counterfactual.
- `memory.ts`: process-tree PSS from `/proc`.

To measure the f32 counterfactual for S4, flip `Real` in `tools/layout/schema.ts`, `pnpm layout`, `pnpm bench --libs=locus3d-worker,locus3d-single --label=real-f32`, and flip it back (`results/s4-real-f32-*` was produced this way).

On a hybrid CPU (performance + efficiency cores) the scheduler may put a case's main thread on either kind, which roughly doubles or halves main-thread numbers between runs. Pin to the performance cores for comparable results, e.g. `taskset -c 0-15 pnpm bench` on an i7-14700F (CPUs 0-15 are its P-core threads); the affinity is recorded in each result file.
