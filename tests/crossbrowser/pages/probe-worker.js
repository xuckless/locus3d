// Worker half of the capability probe: reports worker-side API availability, then reacts to the shared-memory ping.
import { probeGpu, probeWebGl2, probeWebGpuContext, settle } from './probe-lib.js';

const WORKER_PROBES = {
  'worker.navigator.gpu': async () => ({ present: typeof navigator.gpu !== 'undefined' }),
  'worker.requestAdapter': () => probeGpu(),
  'worker.webgpuOffscreenContext': () => probeWebGpuContext(new OffscreenCanvas(16, 16)),
  'worker.webgl2Offscreen': async () => probeWebGl2(new OffscreenCanvas(16, 16)),
  'worker.atomicsWaitAsync': async () => ({ present: typeof Atomics.waitAsync === 'function' }),
};

onmessage = async (e) => {
  if (e.data.kind === 'probe') {
    const out = {};
    for (const [name, fn] of Object.entries(WORKER_PROBES)) out[name] = await settle(fn);
    postMessage({ kind: 'probe', out });
  } else if (e.data.kind === 'memory') {
    // Shared memory received over postMessage: write through it, read what main wrote.
    const view = new Int32Array(e.data.memory.buffer);
    const seenFromMain = Atomics.load(view, 0);
    Atomics.store(view, 1, seenFromMain + 1);
    postMessage({ kind: 'memory', seenFromMain, shared: e.data.memory.buffer instanceof SharedArrayBuffer });
  }
};
