// Negative controls for the instance rules: a main instance on the worker's stack, and allocation from both instances.
// Each runner returns true when it reproduced the hazard.
import { boot, createMainInstance, sleep, u32At, withTimeout } from './harness.js';
import { runStress } from './stress.js';

export const runSharedStack = async (variant, log) => {
  const booted = await boot(variant);
  const main = await createMainInstance(booted, 'shared');
  log.info('main instance left on linker defaults', { main: main.afterConfig, worker: booted.workerInit.globals });
  const result = await runStress({ booted, query: main.exports, readMode: booted.abi.read_seqlock, durationMs: 4000, seed: 3 });
  const corrupted = result.mismatches > 0 || result.traps > 0 || !result.worker.ok;
  log.info(`negative control: shared stack ${corrupted ? 'CORRUPTS' : 'showed no corruption this run'}`, result);
  booted.worker.terminate();
  return corrupted;
};

export const runAlloc = async (variant, log) => {
  const booted = await boot(variant);
  const { abi, memory, call } = booted;
  const main = await createMainInstance(booted, 'own');

  const soloErrors = main.exports.alloc_stress(2000, 11);
  log.check('main instance can allocate from the shared heap when uncontended', soloErrors === 0, { soloErrors });

  const control = new Int32Array(memory.buffer, abi.alloc_control, 1);
  const workerRounds = u32At(memory, abi.alloc_worker_rounds);
  const workerRun = call('allocRun', { seed: 7 }).then((v) => ({ ok: true, ...v }), (e) => ({ ok: false, error: String(e) }));
  await sleep(20);
  const stats = { calls: 0, errors: 0, traps: 0, firstTrap: null };
  const deadline = performance.now() + 3000;
  while (performance.now() < deadline) {
    try {
      stats.errors += main.exports.alloc_stress(64, 13);
      stats.calls += 1;
    } catch (e) {
      // Stop at the first trap: the hazard is shown, and the heap lock is now in an undefined state.
      stats.traps += 1;
      stats.firstTrap = String(e);
      break;
    }
  }
  const roundsAtStop = workerRounds[0];
  Atomics.store(control, 0, 1);
  const worker = await withTimeout(workerRun, 3000, () => ({ ok: false, error: 'worker did not return within 3 s (livelocked or deadlocked on the heap lock)' }));
  const roundsLater = workerRounds[0];
  log.info('concurrent allocation from both instances (shared emmalloc heap, atomics mutex)', { main: stats, worker, workerRounds: roundsAtStop, workerRoundsAfterStop: roundsLater });

  const word = new Int32Array(memory.buffer, abi.alloc_worker_rounds, 1);
  let waitProbe;
  try { waitProbe = { returned: main.exports.wait_probe(abi.alloc_worker_rounds, Atomics.load(word, 0)) }; } catch (e) { waitProbe = { trapped: String(e) }; }
  log.check('memory.atomic.wait32 traps when executed by the main-thread instance', 'trapped' in waitProbe, waitProbe);
  booted.worker.terminate();
  return stats.traps > 0 || stats.errors > 0 || !worker.ok;
};

/** An out-of-bounds wasm load must surface as a RuntimeError on both threads, not kill the page. */
export const runOutOfBounds = async (variant, log) => {
  const booted = await boot(variant);
  const main = await createMainInstance(booted, 'own');
  const addr = booted.limits.maximumPages * 65536 + 64;
  let mainResult;
  try { mainResult = { value: main.exports.peek_u32(addr) }; } catch (e) { mainResult = { trapped: String(e) }; }
  log.check('out-of-bounds load in the main instance traps cleanly', 'trapped' in mainResult, mainResult);
  const workerResult = await booted.call('peek', { addr }).then((v) => v, (e) => ({ trapped: String(e).split('\n')[0] }));
  log.check('out-of-bounds load in the worker instance traps cleanly', 'trapped' in workerResult, workerResult);
  booted.worker.terminate();
};
