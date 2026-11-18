// Messages between main and the engine worker, and the worker's boot phases with their legal transitions.
import type { Addresses } from './addresses.ts';

/**
 * Worker boot phases. `ready` carries the engine's static addresses so main can create its query instance; `failed` is terminal.
 *   instantiating -> requesting-gpu -> ready, and instantiating | requesting-gpu | ready -> failed.
 */
export type WorkerPhase = 'instantiating' | 'requesting-gpu' | 'ready' | 'failed';

export const WORKER_PHASE_TRANSITIONS: Readonly<Record<WorkerPhase, readonly WorkerPhase[]>> = {
  instantiating: ['requesting-gpu', 'failed'],
  'requesting-gpu': ['ready', 'failed'],
  ready: ['failed'],
  failed: [],
};

/** Main -> worker. Sent once; the canvas is transferred. */
export interface BootMessage {
  type: 'boot';
  module: WebAssembly.Module;
  memory: WebAssembly.Memory;
  canvas: OffscreenCanvas;
}

/** Worker -> main. */
export type WorkerMessage =
  | { type: 'phase'; phase: Exclude<WorkerPhase, 'ready' | 'failed'> }
  | { type: 'phase'; phase: 'ready'; addresses: Addresses }
  | { type: 'phase'; phase: 'failed'; message: string }
  /** A non-fatal engine report (e.g. a WebGPU validation error) after boot. */
  | { type: 'error'; message: string };
