// Capability probe (main thread): collects every API the runtime depends on into window.__result = {state, probes}.
import { probeGpu, probeWebGl2, probeWebGpuContext, settle } from './probe-lib.js';

/** Page counts of the largest shared memory maxima to try (64 KiB pages): 4 GiB down to 256 MiB. */
const MAXIMA_PAGES = [65536, 32768, 16384, 8192, 4096];

const MAIN_PROBES = {
  crossOriginIsolated: async () => ({ value: self.crossOriginIsolated }),
  secureContext: async () => ({ value: self.isSecureContext }),
  SharedArrayBuffer: async () => ({ present: typeof SharedArrayBuffer !== 'undefined' }),
  sharedWasmMemory: async () => {
    const results = {};
    for (const maximum of MAXIMA_PAGES) {
      try { new WebAssembly.Memory({ initial: 17, maximum, shared: true }); results[maximum] = 'ok'; } catch (e) { results[maximum] = `${e.name}: ${e.message}`; }
    }
    const best = MAXIMA_PAGES.find((m) => results[m] === 'ok');
    return { ok: best !== undefined, largestMaximumPages: best ?? null, attempts: results };
  },
  atomicsWaitAsync: async () => ({ present: typeof Atomics.waitAsync === 'function' }),
  memoryToResizableBuffer: async () => {
    const memory = new WebAssembly.Memory({ initial: 1, maximum: 4 });
    if (typeof memory.toResizableBuffer !== 'function') return { present: false };
    const buffer = memory.toResizableBuffer();
    memory.grow(1);
    return { present: true, resizable: buffer.resizable, byteLengthAfterGrow: buffer.byteLength };
  },
  offscreenCanvas: async () => ({ present: typeof OffscreenCanvas !== 'undefined', transferControlToOffscreen: typeof HTMLCanvasElement.prototype.transferControlToOffscreen === 'function' }),
  'main.navigator.gpu': async () => ({ present: typeof navigator.gpu !== 'undefined' }),
  'main.requestAdapter': () => probeGpu(),
  'main.webgpuContext': () => probeWebGpuContext(document.createElement('canvas')),
  'main.webgl2': async () => probeWebGl2(document.createElement('canvas')),
};

/** Posts to the probe worker and resolves with its reply of the expected kind. */
const ask = (worker, message, kind) => new Promise((resolve, reject) => {
  worker.addEventListener('message', (e) => { if (e.data.kind === kind) resolve(e.data); });
  worker.addEventListener('error', (e) => reject(new Error(e.message || 'worker error')));
  worker.postMessage(message);
});

window.__result = { state: 'running' };
const probes = {};
for (const [name, fn] of Object.entries(MAIN_PROBES)) probes[name] = await settle(fn);

const workerProbes = await settle(async () => {
  const worker = new Worker(new URL('./probe-worker.js', import.meta.url), { type: 'module' });
  try {
    const out = (await ask(worker, { kind: 'probe' }, 'probe')).out;
    // Shared memory crossing postMessage: main writes, worker reads and writes back. Settled on its own: without isolation the memory exists but cannot be sent.
    if (probes.sharedWasmMemory.ok) {
      out['worker.sharedMemoryPostMessage'] = await settle(async () => {
        const memory = new WebAssembly.Memory({ initial: 1, maximum: 2, shared: true });
        Atomics.store(new Int32Array(memory.buffer), 0, 41);
        const reply = await ask(worker, { kind: 'memory', memory }, 'memory');
        return { ok: reply.seenFromMain === 41 && Atomics.load(new Int32Array(memory.buffer), 1) === 42, shared: reply.shared };
      });
    }
    return out;
  } finally { worker.terminate(); }
});
Object.assign(probes, workerProbes.error ? { 'worker.startup': workerProbes } : workerProbes);
window.__result = { state: 'done', probes, userAgent: navigator.userAgent };
document.body.textContent = JSON.stringify(window.__result, null, 2);
