// Types and the read-mode table shared by the S6 tearing test page and its engine worker.
import type { Addresses } from '../../../js/src/runtime/addresses.ts';

/**
 * How the engine-side worker reads object positions while main mutates them.
 * `protocol`: the real frame protocol (consumeCommits + frame_apply), then checks the render state. Must never tear.
 * `live`: negative control, reads main's live records directly with no protocol. Must tear.
 * `bypass`: negative control, keeps applying the newest commit buffer without taking ownership. Must tear.
 */
export type ReadMode = 'protocol' | 'live' | 'bypass';

export const EXPECT: Record<ReadMode, 'no-tearing' | 'tearing'> = { protocol: 'no-tearing', live: 'tearing', bypass: 'tearing' };

/** Control words in a separate SharedArrayBuffer: main raises STOP when it is done mutating. */
export const CONTROL = { stop: 0, words: 1 } as const;

/** Main -> worker: `start` instantiates the engine (worker replies `ready`); `go` starts reading once handles are known. */
export type MainMessage =
  | { type: 'start'; module: WebAssembly.Module; memory: WebAssembly.Memory; control: SharedArrayBuffer; mode: ReadMode }
  /** Object handles [first, first + count) are mutated as one group. */
  | { type: 'go'; first: number; count: number };

export type WorkerReply =
  | { type: 'ready'; addresses: Addresses }
  | { type: 'done'; stats: WorkerStats }
  | { type: 'failed'; message: string };

export interface WorkerStats {
  /** Observations: applied commits (protocol, bypass) or probe reads (live). */
  observed: number;
  /** Observations where the group did not share one position. */
  mixed: number;
  /** Observations whose value was lower than the previous one (commits applied out of order). */
  backwards: number;
  /** Group value at the end (x of the first object in the state the mode reads). */
  finalValue: number;
}
