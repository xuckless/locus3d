// Shared plumbing for the spike scenarios: boot (memory, module, worker), worker RPC, main instances, check log.
import { instantiate, readAbi, runtimeGlobals, STACK_MODES } from './runtime.js';

/** Collects results; `info` entries are measurements that do not gate the verdict. */
export const createLog = () => {
  const entries = [];
  // Also streamed to the console, so check.ts keeps them if the page later hangs or crashes.
  const add = (entry) => { entries.push(entry); console.info(`[entry] ${JSON.stringify(entry)}`); };
  return {
    entries,
    check: (name, ok, detail = {}) => add({ kind: 'check', name, ok: Boolean(ok), detail }),
    info: (name, detail) => add({ kind: 'info', name, ok: true, detail }),
  };
};

const createRpc = (worker) => {
  let nextId = 0;
  const pending = new Map();
  worker.onmessage = ({ data }) => {
    const p = pending.get(data.id);
    pending.delete(data.id);
    data.ok ? p.resolve(data.value) : p.reject(new Error(`worker: ${data.error}`));
  };
  worker.onerror = (e) => { for (const p of pending.values()) p.reject(new Error(`worker error: ${e.message}`)); pending.clear(); };
  return (cmd, args = {}) => new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, cmd, args });
  });
};

/** Fresh shared memory + worker instance (which runs data init and engine_init exactly once). */
export const boot = async (variant) => {
  const limits = await (await fetch('dist/memory.json')).json();
  const memory = new WebAssembly.Memory({ initial: limits.initialPages, maximum: limits.maximumPages, shared: true });
  const module = await WebAssembly.compileStreaming(fetch(`dist/spike-${variant}.wasm`));
  const worker = new Worker('web/worker.js', { type: 'module' });
  const call = createRpc(worker);
  const workerInit = await call('init', { module, memory });
  return { limits, memory, module, worker, call, abi: workerInit.abi, workerInit };
};

/** A main-thread instance over the booted memory, configured by STACK_MODES[mode] before first use. */
export const createMainInstance = async (booted, mode) => {
  const exports = await instantiate(booted.module, booted.memory, `main/${mode}`);
  const beforeConfig = runtimeGlobals(exports);
  STACK_MODES[mode](exports, booted.abi);
  return { exports, beforeConfig, afterConfig: runtimeGlobals(exports) };
};

export const u32At = (memory, addr) => new Uint32Array(memory.buffer, addr, 1);
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const median = (xs) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

/** Resolves with the promise, or with `onTimeout()` after `ms`. */
export const withTimeout = (promise, ms, onTimeout) =>
  Promise.race([promise, sleep(ms).then(onTimeout)]);
