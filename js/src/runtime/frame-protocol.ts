// Frame commit protocol (S6): how `renderer.render()` hands a consistent snapshot to the engine without either side blocking.
//
// Memory (platform/web: engine.channel, layout abi.Channel): two commit buffers, each with a state word, a frame record,
// update roots and a matrix-entry count (entries in the buffer's matrix-list pool, record snapshots and dirty bits in
// every pool chunk's per-buffer copy); a `published` word (newest commit id), a `wake` word (the engine's wake word,
// bumped by main after every commit and pool request) and a `presented` word (newest commit rendered).
//
// Ownership follows the state word. Main owns Free and Writing buffers, the engine owns Reading buffers, and a Ready
// buffer belongs to whoever wins the compare-exchange on it. All state changes are seq_cst Atomics, so a buffer's
// contents written before a store/CAS into a state are visible to the side that then observes that state (release ->
// acquire). Neither side ever reads or writes a buffer it does not own, so no read can tear and no retry is needed.
//
// Commit (main, never blocks):
//   1. If a buffer is Ready (published, not yet taken), CAS it Ready -> Writing and merge the new dirty records into it.
//   2. Otherwise take the Free buffer (Free -> Writing). One always exists: the engine holds at most one buffer and
//      frees it before acquiring the next, and main publishes a second buffer only once the first was taken.
//   3. Copy dirty live records in, stamp the commit id, Writing -> Ready, then store `published`, bump `wake`, notify.
// Consume (engine thread):
//   CAS a Ready buffer Ready -> Reading, apply it to the render state (Odin frame_apply), Reading -> Free; repeat while
//   one is Ready, render, then store `presented`. The engine renders only from its render state.
import { Channel, COMMIT_BUFFER_COUNT, Commit_Buffer, Commit_State } from '../abi/abi.ts';
import type { Addresses } from './addresses.ts';

/** Commit buffer state names (schema enum Commit_State; its values are what a state word holds, Free = .bss default). */
export type CommitStateName = keyof typeof Commit_State;

export type Actor = 'main' | 'engine';

/** Every legal state change. `cas` may fail (the other side moved first); `store` is only used by the sole owner. */
export const TRANSITIONS: readonly { from: CommitStateName; to: CommitStateName; actor: Actor; op: 'store' | 'cas' }[] = [
  { from: 'Free', to: 'Writing', actor: 'main', op: 'store' },
  { from: 'Writing', to: 'Ready', actor: 'main', op: 'store' }, // release: snapshot and dirty list before the state
  { from: 'Ready', to: 'Writing', actor: 'main', op: 'cas' }, // reopen to merge; fails if the engine took it
  { from: 'Ready', to: 'Reading', actor: 'engine', op: 'cas' }, // acquire
  { from: 'Reading', to: 'Free', actor: 'engine', op: 'store' }, // hand back to main
];

/** The channel's words as indexes into views over engine memory. */
export interface ChannelWords {
  i32: Int32Array;
  f64: Float64Array;
  published: number;
  wake: number;
  presented: number;
  /** Diagnostics words written by the engine thread only (Int32 / Float64 indexes). */
  frames: number;
  applyMs: number;
  renderMs: number;
  /** Byte address of each commit buffer. */
  buffers: readonly number[];
  /** Int32 index of each buffer's state word. */
  states: readonly number[];
  /** Int32 index of each buffer's commit-id word. */
  commits: readonly number[];
}

export const channelWords = (buffer: ArrayBufferLike, addresses: Addresses): ChannelWords => {
  const base = addresses.channel;
  const f = Channel.fields;
  const buffers = Array.from({ length: COMMIT_BUFFER_COUNT }, (_, i) => base + f.buffers.offset + i * Commit_Buffer.stride);
  return {
    i32: new Int32Array(buffer),
    f64: new Float64Array(buffer),
    published: (base + f.published.offset) / 4,
    wake: (base + f.wake.offset) / 4,
    presented: (base + f.presented.offset) / 4,
    frames: (base + f.frames.offset) / 4,
    applyMs: (base + f.apply_ms.offset) / 8,
    renderMs: (base + f.render_ms.offset) / 8,
    buffers,
    states: buffers.map((b) => (b + Commit_Buffer.fields.state.offset) / 4),
    commits: buffers.map((b) => (b + Commit_Buffer.fields.commit.offset) / 4),
  };
};

/** Performs one table transition on buffer `index`. Returns false only for a CAS that lost; throws on an illegal move. */
export const transition = (ch: ChannelWords, index: number, from: CommitStateName, to: CommitStateName, actor: Actor): boolean => {
  const row = TRANSITIONS.find((t) => t.from === from && t.to === to && t.actor === actor);
  if (!row) throw new Error(`frame protocol: ${actor} may not move a buffer ${from} -> ${to}`);
  const word = ch.states[index]!;
  if (row.op === 'cas') return Atomics.compareExchange(ch.i32, word, Commit_State[from], Commit_State[to]) === Commit_State[from];
  const seen = Atomics.load(ch.i32, word);
  if (seen !== Commit_State[from]) throw new Error(`frame protocol: ${actor} expected buffer ${index} ${from}, found state ${seen}`);
  Atomics.store(ch.i32, word, Commit_State[to]);
  return true;
};

/** Main side: wakes the engine thread (after a commit or a pool request). */
export const wakeEngine = (ch: ChannelWords): void => {
  Atomics.add(ch.i32, ch.wake, 1);
  Atomics.notify(ch.i32, ch.wake);
};

/** Main side. Publishes commit ids 1, 2, 3, ...; never waits on the engine. */
export class FrameCommitter {
  #lastCommit = 0;

  constructor(private readonly ch: ChannelWords) {}

  /** Steps 1 and 2 of Commit: a buffer main now owns (Writing). Returns its index; `publish` must follow. */
  begin(): number {
    const { i32, states } = this.ch;
    for (let i = 0; i < states.length; i++) {
      if (Atomics.load(i32, states[i]!) === Commit_State.Ready && transition(this.ch, i, 'Ready', 'Writing', 'main')) return i;
    }
    for (let i = 0; i < states.length; i++) {
      if (Atomics.load(i32, states[i]!) === Commit_State.Free) {
        transition(this.ch, i, 'Free', 'Writing', 'main');
        return i;
      }
    }
    throw new Error(`frame protocol: no buffer for main (states ${states.map((w) => Atomics.load(i32, w)).join(',')})`);
  }

  /** Step 3: stamps the next commit id into buffer `index`, hands it to the engine and wakes it. Returns the id. */
  publish(index: number): number {
    const id = this.#lastCommit + 1;
    this.ch.i32[this.ch.commits[index]!] = id;
    transition(this.ch, index, 'Writing', 'Ready', 'main');
    this.#lastCommit = id;
    Atomics.store(this.ch.i32, this.ch.published, id);
    wakeEngine(this.ch);
    return id;
  }

  get lastCommit(): number {
    return this.#lastCommit;
  }
}

/** Engine side: applies every Ready buffer in order. Returns the newest commit id applied, or 0 if none was Ready. */
export const consumeCommits = (ch: ChannelWords, apply: (bufferIndex: number) => number): number => {
  let newest = 0;
  for (let found = true; found; ) {
    found = false;
    for (let i = 0; i < ch.states.length; i++) {
      if (Atomics.load(ch.i32, ch.states[i]!) !== Commit_State.Ready || !transition(ch, i, 'Ready', 'Reading', 'engine')) continue;
      newest = apply(i);
      transition(ch, i, 'Reading', 'Free', 'engine');
      found = true;
    }
  }
  return newest;
};

/** Engine side: records that commit `id` has been processed and wakes any main-side waiter. */
export const markPresented = (ch: ChannelWords, id: number): void => {
  Atomics.store(ch.i32, ch.presented, id);
  Atomics.notify(ch.i32, ch.presented);
};

type WaitAsyncResult = { async: false; value: 'not-equal' | 'timed-out' } | { async: true; value: Promise<'ok' | 'timed-out'> };

/** Resolves when `i32[index]` is no longer `value` (or immediately if it already differs). Typed Atomics.waitAsync (ES2024). */
export const waitForChange = async (i32: Int32Array, index: number, value: number): Promise<void> => {
  const wait = (Atomics as unknown as { waitAsync(a: Int32Array, i: number, v: number): WaitAsyncResult }).waitAsync(i32, index, value);
  if (wait.async) await wait.value;
};

/**
 * Main side: resolves once the engine has processed commit `id` (rendered it, if the device and canvas size allow).
 * Never blocks. Needs a shared memory unless the commit is already processed (main-single processes synchronously).
 */
export const whenPresented = async (ch: ChannelWords, id: number): Promise<void> => {
  for (let seen = Atomics.load(ch.i32, ch.presented); seen < id; seen = Atomics.load(ch.i32, ch.presented)) {
    await waitForChange(ch.i32, ch.presented, seen);
  }
};
