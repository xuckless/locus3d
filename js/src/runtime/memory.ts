// Engine memory per run mode: which build variant it pairs with, how it is created, and the buffer views bind to.
import type { BuildVariant } from './generated/build.js';
import type { RunMode } from './modes.ts';

/**
 * Engine memory plus the buffer typed-array views are created on. Pools grow the memory after views exist (S5): a
 * resizable buffer's length-tracking views follow growth; otherwise views over `current()` cover what has grown so far
 * and are re-created by RecordStore when a new chunk lies beyond them (shared buffers never detach, so old views stay
 * valid).
 */
export interface EngineMemory {
  memory: WebAssembly.Memory;
  buffer: ArrayBufferLike;
  shared: boolean;
  /** The buffer covering all memory grown so far. */
  current(): ArrayBufferLike;
}

/** Descending maxima for a shared memory (S5): start at the variant's maximum, retry smaller on RangeError. */
const SHARED_MAXIMUM_FALLBACKS_PAGES = [16384, 8192, 4096] as const;

type ResizableMemory = WebAssembly.Memory & { toResizableBuffer?: () => ArrayBufferLike };

/**
 * Non-shared memory: one resizable buffer when supported (length-tracking views survive growth). Shared memory keeps
 * plain views over `memory.buffer`: they never detach, cover what had grown when made, and are measurably faster than
 * length-tracking views on the S4 write path (RecordStore re-creates its views when a new chunk lies beyond them).
 */
const wrap = (memory: WebAssembly.Memory, shared: boolean): EngineMemory => {
  const resizable = (memory as ResizableMemory).toResizableBuffer;
  if (typeof resizable === 'function' && !shared) {
    const buffer = resizable.call(memory);
    return { memory, buffer, shared, current: () => buffer };
  }
  return { memory, buffer: memory.buffer, shared, current: () => memory.buffer };
};

const createShared = (v: BuildVariant): EngineMemory => {
  const maxima = [v.maximumPages, ...SHARED_MAXIMUM_FALLBACKS_PAGES.filter((p) => p < v.maximumPages)];
  let lastError: unknown = null;
  for (const maximum of maxima) {
    try {
      return wrap(new WebAssembly.Memory({ initial: v.initialPages, maximum, shared: true }), true);
    } catch (e) {
      if (!(e instanceof RangeError)) throw e;
      lastError = e;
    }
  }
  throw new Error(`could not reserve a shared engine memory: ${String(lastError)}`);
};

/**
 * Non-shared memory detaches every view on grow. With toResizableBuffer() one resizable buffer follows growth;
 * without it the memory is created at full size so it never grows (costs address space, not RSS; S5).
 */
const createSingle = (v: BuildVariant): EngineMemory => {
  const probe = new WebAssembly.Memory({ initial: 1, maximum: 1 }) as ResizableMemory;
  if (typeof probe.toResizableBuffer === 'function') return wrap(new WebAssembly.Memory({ initial: v.initialPages, maximum: v.maximumPages }), false);
  const memory = new WebAssembly.Memory({ initial: v.maximumPages, maximum: v.maximumPages });
  return { memory, buffer: memory.buffer, shared: false, current: () => memory.buffer };
};

/** Run mode -> build variant and memory constructor. */
export const MEMORY_PLANS: Record<RunMode, { variant: 'shared' | 'single'; create: (v: BuildVariant) => EngineMemory }> = {
  'worker-shared': { variant: 'shared', create: createShared },
  'main-single': { variant: 'single', create: createSingle },
};

/** Decodes UTF-8 at [ptr, ptr+len). Copies first: TextDecoder rejects views on a SharedArrayBuffer. */
export const readUtf8 = (buffer: ArrayBufferLike, ptr: number, len: number): string =>
  new TextDecoder().decode(new Uint8Array(buffer, ptr, len).slice());

/** Wraps a memory received from another thread (worker side); it is always shared there. */
export const adoptSharedMemory = (memory: WebAssembly.Memory): EngineMemory => wrap(memory, true);
