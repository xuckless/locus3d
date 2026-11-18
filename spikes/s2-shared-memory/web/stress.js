// Concurrency stress: the worker ticks the scene while main issues synchronous raycasts and checks each against the oracle.
import { explainHit, isValidHit, makeRay, mulberry32, worldSpheres } from './oracle.js';

/**
 * Runs for `durationMs` with the worker Running, querying through `query` (the main instance's exports)
 * with read mode `readMode`. Returns counts; never throws for a trapped query (that is a result).
 */
export const runStress = async ({ booted, query, readMode, durationMs, seed }) => {
  const { abi, memory, call } = booted;
  const control = new Int32Array(memory.buffer, abi.control, 1);
  const hit = new DataView(memory.buffer, abi.query_hit, 16);
  const sphereCache = new Map();
  const spheresFor = (gen) => {
    if (!sphereCache.has(gen)) {
      if (sphereCache.size > 64) sphereCache.clear();
      sphereCache.set(gen, worldSpheres(abi.object_count, abi.base_radius, gen));
    }
    return sphereCache.get(gen);
  };

  const firstGen = 1;
  Atomics.store(control, 0, abi.control_running);
  const run = call('run', { firstGen }).then((v) => ({ ok: true, ...v }), (e) => ({ ok: false, error: String(e) }));

  const rng = mulberry32(seed);
  const stats = { queries: 0, hits: 0, mismatches: 0, traps: 0, firstTrap: null, retries: 0, maxRetries: 0, gens: new Set(), firstMismatch: null };
  const deadline = performance.now() + durationMs;
  while (performance.now() < deadline) {
    const ray = makeRay(rng);
    try {
      query.query_raycast(...ray.o, ...ray.d, readMode, abi.query_hit);
    } catch (e) {
      stats.traps += 1;
      stats.firstTrap ??= String(e);
      continue;
    }
    const result = { index: hit.getInt32(abi.hit_index, true), t: hit.getFloat32(abi.hit_t, true), gen: hit.getUint32(abi.hit_gen, true), retries: hit.getUint32(abi.hit_retries, true) };
    stats.queries += 1;
    stats.hits += result.index >= 0 ? 1 : 0;
    stats.retries += result.retries;
    stats.maxRetries = Math.max(stats.maxRetries, result.retries);
    stats.gens.add(result.gen);
    if (!isValidHit(spheresFor(result.gen), ray, result)) {
      stats.mismatches += 1;
      stats.firstMismatch ??= { ray, result, oracle: explainHit(spheresFor(result.gen), ray, result), oraclePrevGen: explainHit(spheresFor(result.gen - 1), ray, result), oracleNextGen: explainHit(spheresFor(result.gen + 1), ray, result) };
    }
  }

  Atomics.store(control, 0, abi.control_stop);
  Atomics.notify(control, 0);
  const worker = await Promise.race([run, new Promise((r) => setTimeout(() => r({ ok: false, error: 'worker did not stop within 5 s' }), 5000))]);
  return { ...stats, gens: stats.gens.size, worker, workerTicks: worker.ok ? worker.nextGen - firstGen : null, durationMs };
};
