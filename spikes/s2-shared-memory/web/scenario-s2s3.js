// S2 (shared memory round trip) and S3 (two instances, init-once, own stack/TLS, concurrent queries, wake signal).
import { boot, createMainInstance, median, sleep, u32At } from './harness.js';
import { runStress } from './stress.js';

const s2RoundTrip = async (booted, log) => {
  const { abi, memory, call } = booted;
  const n = Math.min(1000, abi.s2_capacity);
  const input = new Float32Array(memory.buffer, abi.s2_in, n);
  const output = new Float32Array(memory.buffer, abi.s2_out, n);
  let expectedSum = 0;
  for (let i = 0; i < n; i++) { input[i] = i * 0.5 - 3; expectedSum += Math.fround(input[i]); }
  const { sum } = await call('s2', { n });
  const wrong = [...output].findIndex((v, i) => v !== Math.fround(input[i] * 2 + 1));
  log.check('S2 main writes via typed array, worker wasm reads them (sum)', Math.abs(sum - expectedSum) < 1e-2, { sum, expectedSum });
  log.check('S2 worker wasm writes, main typed array sees them', wrong === -1, { n, firstWrongIndex: wrong });
};

const initState = ({ abi, memory }) => ({
  dataSentinel: u32At(memory, abi.data_sentinel)[0],
  engineState: u32At(memory, abi.engine_state)[0],
  initCount: u32At(memory, abi.engine_init_count)[0],
});

const wakeSignal = async (booted, log, tickMs) => {
  const { abi, memory, call } = booted;
  const control = new Int32Array(memory.buffer, abi.control, 1);
  const latest = new Int32Array(memory.buffer, abi.latest, 1);
  let mainWaitError = null;
  try { Atomics.wait(latest, 0, Atomics.load(latest, 0), 0); } catch (e) { mainWaitError = String(e); }
  log.check('Atomics.wait on the main thread throws (main must never block)', mainWaitError !== null, { error: mainWaitError });

  Atomics.store(control, 0, abi.control_paused);
  const run = call('run', { firstGen: Atomics.load(latest, 0) + 1 });
  await sleep(50);
  const pausedGen = Atomics.load(latest, 0);
  await sleep(150);
  log.check('paused worker sleeps in memory.atomic.wait32 (no ticks for 150 ms)', Atomics.load(latest, 0) === pausedGen, { pausedGen, after: Atomics.load(latest, 0) });

  const latencies = [];
  const asyncKinds = new Set();
  for (let round = 0; round < 20; round++) {
    const gen = Atomics.load(latest, 0);
    const t0 = performance.now();
    Atomics.store(control, 0, abi.control_running);
    Atomics.notify(control, 0);
    const waited = Atomics.waitAsync(latest, 0, gen, 1000);
    asyncKinds.add(waited.async ? 'async' : waited.value);
    const outcome = waited.async ? await waited.value : waited.value;
    latencies.push(performance.now() - t0);
    Atomics.store(control, 0, abi.control_paused);
    if (outcome === 'timed-out') break;
    await sleep(10);
  }
  Atomics.store(control, 0, abi.control_stop);
  Atomics.notify(control, 0);
  const { nextGen } = await run;
  log.check('Atomics.notify from main wakes the wasm waiter; Atomics.waitAsync on main sees the next tick', latencies.length === 20 && latencies.every((ms) => ms < 1000), {
    rounds: latencies.length, medianWakeToTickMs: median(latencies), maxMs: Math.max(...latencies), waitAsyncResults: [...asyncKinds], tickMs, nextGen,
  });
};

export const runS2S3 = async (variant, log) => {
  const booted = await boot(variant);
  const { abi, memory, workerInit } = booted;
  log.check('page is cross-origin isolated and memory.buffer is a SharedArrayBuffer', self.crossOriginIsolated && memory.buffer instanceof SharedArrayBuffer, { crossOriginIsolated: self.crossOriginIsolated });
  log.info('worker instance runtime globals after init', workerInit.globals);

  await s2RoundTrip(booted, log);

  const beforeMain = initState(booted);
  const main = await createMainInstance(booted, 'own');
  const afterMain = initState(booted);
  log.check('data/bss initialised exactly once: second instantiation kept worker-written .data and .bss', beforeMain.dataSentinel === abi.data_sentinel_worker && beforeMain.engineState === abi.engine_initialised && afterMain.dataSentinel === abi.data_sentinel_worker && afterMain.engineState === abi.engine_initialised && afterMain.initCount === 1, { beforeMain, afterMain });
  log.info('second instance globals before configuration (linker defaults: worker stack top, TLS base 0)', main.beforeConfig);
  log.check('main instance has its own stack pointer and TLS block', main.afterConfig.stackPointer === abi.query_stack_top && main.afterConfig.tlsBase === abi.query_tls_base && main.afterConfig.tlsBase !== workerInit.globals.tlsBase, { main: main.afterConfig, worker: workerInit.globals });

  const mainTls = [main.exports.tls_sentinel_bump(), main.exports.tls_sentinel_bump(), main.exports.tls_sentinel_bump()];
  const workerTls = await booted.call('tlsBump');
  log.check('proc-local @(thread_local) is per instance (independent counters, distinct addresses)', mainTls.join() === '1,2,3' && workerTls.value === 1 && main.exports.tls_sentinel_addr() !== workerTls.addr, { mainTls, mainAddr: main.exports.tls_sentinel_addr(), workerTls });
  const mainPackageTls = main.exports.package_tls_sentinel_bump();
  log.check('Odin quirk: package-level @(thread_local) is NOT thread-local on wasm (one global shared by both instances)', workerTls.packageValue === 1 && mainPackageTls === 2 && main.exports.package_tls_sentinel_addr() === workerTls.packageAddr, { workerPackageValue: workerTls.packageValue, mainPackageValue: mainPackageTls, addr: workerTls.packageAddr });

  const synced = await runStress({ booted, query: main.exports, readMode: abi.read_seqlock, durationMs: 4000, seed: 1 });
  log.check('S3 concurrent: worker ticks while main raycasts synchronously; every answer matches the oracle', synced.worker.ok && synced.mismatches === 0 && synced.traps === 0 && synced.queries > 200 && synced.gens >= 10, synced);
  log.check('main stack pointer balanced after stress', main.exports.__stack_pointer.value === abi.query_stack_top, { sp: main.exports.__stack_pointer.value });

  const torn = await runStress({ booted, query: main.exports, readMode: abi.read_unsynchronized, durationMs: 3000, seed: 2 });
  log.info('negative control: unsynchronized reads of the world buffer (mismatches = torn/stale reads)', torn);

  const tickMs = synced.workerTicks ? synced.durationMs / synced.workerTicks : null;
  await wakeSignal(booted, log, tickMs);
  booted.worker.terminate();
};
