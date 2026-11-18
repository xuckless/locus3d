// Main-thread runtime: boots the engine in the selected run mode and exposes commit/present to the renderer facade.
import { Channel } from '../abi/abi.ts';
import type { Addresses } from './addresses.ts';
import { createGpuHost, instantiateEngine, instantiateQuery, stepEngine, type EngineExports } from './engine.ts';
import { channelWords, FrameCommitter, waitForChange, wakeEngine, whenPresented, type ChannelWords } from './frame-protocol.ts';
import { VARIANTS, type BuildVariant } from './generated/build.js';
import type { HostHandlers } from './imports.ts';
import { MEMORY_PLANS, type EngineMemory } from './memory.ts';
import type { RunMode } from './modes.ts';
import { RecordStore } from './records.ts';
import type { BootMessage, WorkerMessage } from './worker-messages.ts';

/** Runtime lifecycle; a Runtime exists only once booted (boot failures reject startRuntime instead). */
export type RuntimeState = 'ready' | 'failed' | 'disposed';

const RUNTIME_TRANSITIONS: Readonly<Record<RuntimeState, readonly RuntimeState[]>> = {
  ready: ['failed', 'disposed'],
  failed: ['disposed'],
  disposed: [],
};

/**
 * What a mode's boot produces. `afterCommit` runs the engine step where the engine lives on main; `grow` serves a
 * pool request (main-single: synchronously; worker-shared: the wake that follows every request does it).
 */
interface Booted {
  mem: EngineMemory;
  addresses: Addresses;
  query: EngineExports;
  afterCommit: () => void;
  grow: () => void;
  dispose: () => void;
}

/** Reports from the engine after boot, routed to the runtime that owns it. */
interface Sink {
  error(message: string): void;
  failure(message: string): void;
}

const compile = async (v: BuildVariant): Promise<WebAssembly.Module> => {
  const response = await fetch(v.url);
  if (!response.ok) throw new Error(`locus3d: could not fetch engine ${v.url} (HTTP ${response.status})`);
  return WebAssembly.compile(await response.arrayBuffer());
};

/** Worker-shared: the worker instance first (engine init + GPU), then the read-only query instance on main. */
const bootWorkerShared = async (canvas: HTMLCanvasElement, sink: Sink): Promise<Booted> => {
  const plan = MEMORY_PLANS['worker-shared'];
  const module = await compile(VARIANTS[plan.variant]);
  const mem = plan.create(VARIANTS[plan.variant]);
  const worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module', name: 'locus3d-engine' });
  const addresses = await new Promise<Addresses>((resolve, reject) => {
    let booted = false;
    worker.onmessage = ({ data }: MessageEvent<WorkerMessage>) => {
      if (data.type === 'error') sink.error(data.message);
      else if (data.phase === 'ready') { booted = true; resolve(data.addresses); }
      else if (data.phase === 'failed') {
        if (booted) sink.failure(data.message);
        else reject(new Error(`locus3d engine worker failed: ${data.message}`));
      }
    };
    worker.onerror = (e) => {
      const message = `locus3d engine worker error: ${e.message}`;
      if (booted) sink.failure(message);
      else reject(new Error(message));
    };
    worker.onmessageerror = () => reject(new Error('locus3d engine worker: message could not be deserialized'));
    const offscreen = canvas.transferControlToOffscreen();
    const boot: BootMessage = { type: 'boot', module, memory: mem.memory, canvas: offscreen };
    worker.postMessage(boot, [offscreen]);
  }).catch((e: unknown) => { worker.terminate(); throw e; });
  const queryHost: HostHandlers = {
    gpuPhase: () => { throw new Error('query instance reported a GPU phase'); },
    error: (message) => sink.error(`query instance: ${message}`),
  };
  const query = await instantiateQuery(module, mem, addresses, queryHost);
  return { mem, addresses, query, afterCommit: () => {}, grow: () => {}, dispose: () => worker.terminate() };
};

/** Main-single: one engine instance on main over a non-shared memory; it also serves queries. */
const bootMainSingle = async (canvas: HTMLCanvasElement, sink: Sink): Promise<Booted> => {
  const plan = MEMORY_PLANS['main-single'];
  const module = await compile(VARIANTS[plan.variant]);
  const mem = plan.create(VARIANTS[plan.variant]);
  const gpu = createGpuHost(sink);
  const engine = await instantiateEngine(module, mem, canvas, gpu.host, 'main');
  engine.exports.gpu_start();
  await gpu.ready;
  const ch = channelWords(mem.buffer, engine.addresses);
  return {
    mem, addresses: engine.addresses, query: engine.exports,
    afterCommit: () => { stepEngine(ch, engine.exports); },
    grow: () => { engine.exports.pools_grow(); },
    dispose: () => {},
  };
};

const BOOT: Record<RunMode, (canvas: HTMLCanvasElement, sink: Sink) => Promise<Booted>> = {
  'worker-shared': bootWorkerShared,
  'main-single': bootMainSingle,
};

/** Engine-thread CPU times of the newest rendered frame and the number of frames rendered so far. */
export interface EngineStats {
  frames: number;
  applyMs: number;
  renderMs: number;
}

/** A running engine bound to one canvas. Created by startRuntime; the renderer facade is its only user. */
export class Runtime {
  readonly mode: RunMode;
  readonly records: RecordStore;
  /** Read-only engine entry points callable synchronously on main (query instance, or the single instance). */
  readonly query: EngineExports;
  readonly addresses: Addresses;
  #state: RuntimeState = 'ready';
  #failure: string | null = null;
  #booted: Booted;
  #channel: ChannelWords;
  #committer: FrameCommitter;

  /** Use startRuntime. */
  constructor(mode: RunMode, booted: Booted) {
    this.mode = mode;
    this.#booted = booted;
    this.addresses = booted.addresses;
    this.query = booted.query;
    this.records = new RecordStore(booted.mem, booted.addresses);
    this.#channel = channelWords(booted.mem.buffer, booted.addresses);
    this.#committer = new FrameCommitter(this.#channel);
    this.records.onRequest = () => {
      booted.grow();
      wakeEngine(this.#channel);
      this.records.refreshViews();
    };
  }

  get state(): RuntimeState {
    return this.#state;
  }

  /** Why the runtime failed, or null. */
  get failure(): string | null {
    return this.#failure;
  }

  /** A commit buffer main now owns (protocol steps 1-2); fill it, then `publish`. Never blocks. */
  beginCommit(): number {
    if (this.#state !== 'ready') throw new Error(`locus3d: cannot render, engine is ${this.#state}${this.#failure ? `: ${this.#failure}` : ''}`);
    this.records.refreshViews();
    return this.#committer.begin();
  }

  /** Byte address of commit buffer `index`. */
  bufferAddress(index: number): number {
    return this.#channel.buffers[index]!;
  }

  /** Hands buffer `index` to the engine and wakes it. Returns the commit id. */
  publish(index: number): number {
    const id = this.#committer.publish(index);
    this.#booted.afterCommit();
    return id;
  }

  /** Resolves when the engine has published more chunks of pool `pool` than `count` (worker-shared only). */
  async poolGrown(pool: number, count: number): Promise<void> {
    const word = this.records.tables.countWord(pool);
    for (let seen = Atomics.load(this.#channel.i32, word); seen <= count; seen = Atomics.load(this.#channel.i32, word)) {
      await waitForChange(this.#channel.i32, word, seen);
    }
  }

  /** Resolves once the engine has processed commit `id` (default: the latest). */
  presented(id = this.#committer.lastCommit): Promise<void> {
    return whenPresented(this.#channel, id);
  }

  /** Engine-thread diagnostics of the newest rendered frame (unsynchronised reads; for benchmarks and tests). */
  engineStats(): EngineStats {
    const ch = this.#channel;
    return { frames: Atomics.load(ch.i32, ch.frames), applyMs: ch.f64[ch.applyMs]!, renderMs: ch.f64[ch.renderMs]! };
  }

  /** renderer.info.render counts of the newest frame the engine drew (unsynchronised reads). */
  renderInfo(): { calls: number; triangles: number } {
    const base = this.addresses.channel;
    const records = this.records;
    return {
      calls: Atomics.load(records.u32, (base + Channel.fields.render_calls.offset) / 4),
      triangles: new Float64Array(records.u8.buffer)[(base + Channel.fields.render_triangles.offset) / 8]!,
    };
  }

  /** Called for a fatal engine report after boot. */
  fail(message: string): void {
    if (this.#state !== 'ready') return;
    this.#failure = message;
    this.#enter('failed');
    console.error(`locus3d: engine failed: ${message}`);
  }

  dispose(): void {
    if (this.#state === 'disposed') return;
    this.records.disposed = true;
    this.#booted.dispose();
    this.#enter('disposed');
  }

  #enter(next: RuntimeState): void {
    if (!RUNTIME_TRANSITIONS[this.#state].includes(next)) throw new Error(`locus3d runtime: illegal transition ${this.#state} -> ${next}`);
    this.#state = next;
  }
}

/** Boots the engine for `canvas` in `mode`. Rejects if the engine or GPU fails to start (worker errors included). */
export const startRuntime = async (canvas: HTMLCanvasElement, mode: RunMode): Promise<Runtime> => {
  let runtime: Runtime | null = null;
  const early: string[] = [];
  const sink: Sink = {
    error: (message) => console.error(`locus3d engine: ${message}`),
    failure: (message) => { if (runtime) runtime.fail(message); else early.push(message); },
  };
  runtime = new Runtime(mode, await BOOT[mode](canvas, sink));
  for (const message of early) runtime.fail(message);
  return runtime;
};
