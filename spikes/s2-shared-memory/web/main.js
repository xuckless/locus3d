// Page entry: runs the scenario named in ?scenario= against ?wasm=debug|speed and publishes window.__result.
import { createLog } from './harness.js';
import { runS2S3 } from './scenario-s2s3.js';
import { runAlloc, runOutOfBounds, runSharedStack } from './scenario-hazards.js';
import { runS5 } from './scenario-s5.js';

/** scenario name -> runner(variant, log) */
const SCENARIOS = { s2s3: runS2S3, sharedstack: runSharedStack, alloc: runAlloc, oob: runOutOfBounds, s5: runS5 };

const params = new URLSearchParams(location.search);
const scenario = params.get('scenario') ?? 's2s3';
const variant = params.get('wasm') ?? 'debug';
const log = createLog();
window.__result = { state: 'running' };
try {
  const value = await SCENARIOS[scenario](variant, log);
  window.__result = { state: 'done', scenario, variant, value, entries: log.entries };
} catch (e) {
  window.__result = { state: 'failed', scenario, variant, error: String(e && e.stack || e), entries: log.entries };
}
document.body.textContent = JSON.stringify(window.__result, null, 2);
