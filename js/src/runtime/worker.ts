// Engine worker entry (worker-shared mode): instantiates the engine over main's shared memory, starts the GPU on the
// transferred OffscreenCanvas, reports its phase, then renders every published commit. All WebGPU calls happen here.
/// <reference lib="webworker" />
import type { Addresses } from './addresses.ts';
import { createGpuHost, instantiateEngine, stepEngine, type EngineInstance } from './engine.ts';
import { channelWords, waitForChange } from './frame-protocol.ts';
import { adoptSharedMemory } from './memory.ts';
import { WORKER_PHASE_TRANSITIONS, type BootMessage, type WorkerMessage, type WorkerPhase } from './worker-messages.ts';

declare const self: DedicatedWorkerGlobalScope;

let phase: WorkerPhase = 'instantiating';

const post = (m: WorkerMessage) => self.postMessage(m);

/** The single place the worker's phase changes; posts every change to main. */
const enter = (next: WorkerMessage & { type: 'phase' }) => {
  if (!WORKER_PHASE_TRANSITIONS[phase].includes(next.phase)) {
    if (phase === 'failed') return; // already reported; later failures are noise
    throw new Error(`engine worker: illegal phase change ${phase} -> ${next.phase}`);
  }
  phase = next.phase;
  post(next);
};

/** Reports a fatal error to main (message only; the full error is logged here, in the worker's console). */
const fail = (e: unknown) => {
  console.error('locus3d engine worker:', e);
  enter({ type: 'phase', phase: 'failed', message: e instanceof Error ? e.message : String(e) });
};

/**
 * Runs on every wake: grows the pools toward what main asked for, then renders new commits. Awaits between wakes so
 * WebGPU promises run and the canvas presents. Reading `wake` before the work means a wake during it is not lost.
 */
const frameLoop = async (engine: EngineInstance, memory: WebAssembly.Memory, addresses: Addresses) => {
  const ch = channelWords(memory.buffer, addresses);
  for (;;) {
    const seen = Atomics.load(ch.i32, ch.wake);
    engine.exports.pools_grow();
    stepEngine(ch, engine.exports);
    await waitForChange(ch.i32, ch.wake, seen);
  }
};

/** Boot sequence; the worker starts in `instantiating` (main assumes it), every later phase is posted. */
const start = async ({ module, memory, canvas }: BootMessage) => {
  const gpu = createGpuHost({ error: (message) => post({ type: 'error', message }), failure: (message) => fail(new Error(message)) });
  const engine = await instantiateEngine(module, adoptSharedMemory(memory), canvas, gpu.host, 'worker');
  enter({ type: 'phase', phase: 'requesting-gpu' });
  engine.exports.gpu_start();
  await gpu.ready;
  enter({ type: 'phase', phase: 'ready', addresses: engine.addresses });
  await frameLoop(engine, memory, engine.addresses);
};

self.addEventListener('message', (e: MessageEvent<BootMessage>) => {
  if (e.data?.type === 'boot') start(e.data).catch(fail);
});
self.addEventListener('error', (e) => fail(e.error ?? e.message));
self.addEventListener('unhandledrejection', (e) => fail(e.reason));
