// S6 test worker: the engine side. Instantiates the real engine module (no GPU), then reads the mutated group per the
// requested mode as fast as it can until main raises STOP, and reports what it saw.
/// <reference lib="webworker" />
import { Object_Chunk, Object_Groups, Object_Position, Pool_Kind, Probe_Source, Real } from '../../../js/src/abi/abi.ts';
import type { Addresses } from '../../../js/src/runtime/addresses.ts';
import { instantiateEngine, type EngineExports } from '../../../js/src/runtime/engine.ts';
import { channelWords, consumeCommits, type ChannelWords } from '../../../js/src/runtime/frame-protocol.ts';
import { adoptSharedMemory } from '../../../js/src/runtime/memory.ts';
import { PoolTables } from '../../../js/src/runtime/pools.ts';
import { RealArray } from '../../../js/src/runtime/real.ts';
import { CONTROL, type MainMessage, type ReadMode, type WorkerReply, type WorkerStats } from './frame-commit.shared.ts';

declare const self: DedicatedWorkerGlobalScope;

const post = (m: WorkerReply) => self.postMessage(m);

interface Ctx {
  exports: EngineExports;
  addresses: Addresses;
  ch: ChannelWords;
  real: RealArray;
  tables: PoolTables;
  first: number;
  count: number;
}

type Copy = 'live' | 'render';

/** x of the first group object in copy `copy` of its (first) object chunk. */
const firstX = (c: Ctx, copy: Copy) =>
  c.real[(c.tables.chunkAddress(Pool_Kind.Object, 0) + Object_Chunk.fields[copy].offset + Object_Groups.fields.position.offset + (c.first - 1) * Object_Position.stride) / Real.bytes]!;

/** One observation per mode; returns the value seen and whether the group was uniform, or null if nothing new. */
const OBSERVE: Record<ReadMode, (c: Ctx, last: { commit: number }) => { value: number; uniform: boolean } | null> = {
  protocol: (c) => {
    const newest = consumeCommits(c.ch, (i) => c.exports.frame_apply(i));
    if (newest === 0) return null;
    return { value: firstX(c, 'render'), uniform: c.exports.probe_positions_uniform(Probe_Source.Render, c.first, c.count) === 1 };
  },
  live: (c) => ({ value: firstX(c, 'live'), uniform: c.exports.probe_positions_uniform(Probe_Source.Live, c.first, c.count) === 1 }),
  bypass: (c, last) => {
    // Deliberately ignores the buffer state words: keeps applying the newest buffer, which main may be writing now.
    let newest = -1;
    for (let i = 0; i < c.ch.buffers.length; i++) if (newest < 0 || c.ch.i32[c.ch.commits[i]!]! > c.ch.i32[c.ch.commits[newest]!]!) newest = i;
    const commit = c.ch.i32[c.ch.commits[newest]!]!;
    if (commit === 0) return null;
    last.commit = commit;
    c.exports.frame_apply(newest);
    return { value: firstX(c, 'render'), uniform: c.exports.probe_positions_uniform(Probe_Source.Render, c.first, c.count) === 1 };
  },
};

type Start = Extract<MainMessage, { type: 'start' }>;

/** Engine instance without a GPU: the protocol and frame_apply are what is under test, not rendering. */
const start = async ({ module, memory }: Start) => {
  const mem = adoptSharedMemory(memory);
  const engine = await instantiateEngine(module, mem, new OffscreenCanvas(1, 1), { gpuPhase: () => {}, error: (m) => { throw new Error(m); } }, 'test-engine');
  post({ type: 'ready', addresses: engine.addresses });
  return {
    exports: engine.exports, addresses: engine.addresses, ch: channelWords(mem.buffer, engine.addresses), real: new RealArray(mem.current()), // after init grew the pools
    tables: new PoolTables(new Int32Array(mem.buffer), engine.addresses.pools),
  };
};

/** Observes until main raises STOP. Blocks this worker's event loop on purpose (it only waits for STOP). */
const observe = (c: Ctx, control: SharedArrayBuffer, mode: ReadMode) => {
  const stop = new Int32Array(control);
  const stats: WorkerStats = { observed: 0, mixed: 0, backwards: 0, finalValue: 0 };
  const last = { commit: 0 };
  let previous = -Infinity;
  const observeOnce = () => {
    const seen = OBSERVE[mode](c, last);
    if (seen === null) return false;
    stats.observed++;
    if (!seen.uniform) stats.mixed++;
    if (seen.value < previous) stats.backwards++;
    previous = seen.value;
    return true;
  };
  while (Atomics.load(stop, CONTROL.stop) === 0) {
    const wake = Atomics.load(c.ch.i32, c.ch.wake);
    // Sleep only when there is nothing new (bounded, so STOP is noticed); the worker may block, main never does.
    if (!observeOnce() && mode !== 'live') Atomics.wait(c.ch.i32, c.ch.wake, wake, 20);
  }
  observeOnce(); // main's final commit
  stats.finalValue = mode === 'live' ? firstX(c, 'live') : firstX(c, 'render');
  post({ type: 'done', stats });
};

const fail = (err: unknown) => post({ type: 'failed', message: err instanceof Error ? (err.stack ?? err.message) : String(err) });

let started: { start: Start; engine: Promise<Omit<Ctx, 'first' | 'count'>> } | null = null;
self.onmessage = ({ data }: MessageEvent<MainMessage>) => {
  if (data.type === 'start') {
    started = { start: data, engine: start(data) };
    started.engine.catch(fail);
    return;
  }
  if (!started) return fail(new Error('go before start'));
  const { start: s, engine } = started;
  engine.then((e) => observe({ ...e, first: data.first, count: data.count }, s.control, s.mode)).catch(fail);
};
