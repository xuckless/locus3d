// Run modes and the declarative capability -> mode table; the page's capabilities pick exactly one mode.

/**
 * `worker-shared`: engine instance in a Worker drawing to a transferred OffscreenCanvas over a shared memory,
 *   plus a read-only query instance on main.
 * `main-single`: the same engine as one instance on the main thread over a non-shared memory; no second instance.
 */
export type RunMode = 'worker-shared' | 'main-single';

/** What the page offers, detected once. */
export interface Capabilities {
  crossOriginIsolated: boolean;
  sharedArrayBuffer: boolean;
  offscreenCanvas: boolean;
  webgpu: boolean;
}

export type Capability = keyof Capabilities;

/** First row whose requirements all hold wins. The last row requires nothing, so a mode is always chosen. */
export const MODE_TABLE: readonly { mode: RunMode; requires: readonly Capability[] }[] = [
  { mode: 'worker-shared', requires: ['crossOriginIsolated', 'sharedArrayBuffer', 'offscreenCanvas', 'webgpu'] },
  { mode: 'main-single', requires: [] },
];

/** Reads the capabilities of `scope` (the page's global object). WebGPU in workers is assumed to follow `navigator.gpu` on main. */
export const detectCapabilities = (scope: typeof globalThis): Capabilities => ({
  crossOriginIsolated: scope.crossOriginIsolated === true,
  sharedArrayBuffer: typeof scope.SharedArrayBuffer === 'function',
  offscreenCanvas: typeof scope.OffscreenCanvas === 'function' && typeof scope.HTMLCanvasElement === 'function' && 'transferControlToOffscreen' in scope.HTMLCanvasElement.prototype,
  webgpu: typeof scope.navigator === 'object' && 'gpu' in scope.navigator,
});

export const selectMode = (caps: Capabilities): RunMode => {
  const row = MODE_TABLE.find((r) => r.requires.every((c) => caps[c]));
  if (!row) throw new Error('MODE_TABLE has no fallback row');
  return row.mode;
};
