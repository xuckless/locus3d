// S6 test page (main thread): real facades over the real record store and frame protocol mutate a group of objects
// coherently (every object in a frame gets the same value) while the engine worker reads.
import { Object3D } from '../../../js/src/core/Object3D.ts';
import { prepareRoot } from '../../../js/src/core/object-binding.ts';
import { node } from '../../../js/src/core/object-state.ts';
import { channelWords, FrameCommitter } from '../../../js/src/runtime/frame-protocol.ts';
import { VARIANTS } from '../../../js/src/runtime/generated/build.js';
import { MEMORY_PLANS } from '../../../js/src/runtime/memory.ts';
import { RecordStore } from '../../../js/src/runtime/records.ts';
import { Scene } from '../../../js/src/scenes/Scene.ts';
import { CONTROL, type MainMessage, type ReadMode, type WorkerReply, type WorkerStats } from './frame-commit.shared.ts';

/** Fits the engine's first object chunk with the scene (the test engine grows no pools). */
const GROUP_SIZE = 4000;

export interface FrameCommitResult {
  mode: ReadMode;
  commits: number;
  mainLastValue: number;
  mainMs: number;
  stats: WorkerStats;
}

/** Next message from the worker; a `failed` reply or a worker error rejects. */
const nextReply = (worker: Worker) => new Promise<WorkerReply>((resolve, reject) => {
  worker.onmessage = (e: MessageEvent<WorkerReply>) => (e.data.type === 'failed' ? reject(new Error(`worker: ${e.data.message}`)) : resolve(e.data));
  worker.onerror = (e) => reject(new Error(`worker error: ${e.message}`));
});

const send = (worker: Worker, m: MainMessage) => worker.postMessage(m);

/** Runs one read mode for `ms` (URL params `mode`, `ms`). */
export const run = async (params: URLSearchParams): Promise<FrameCommitResult> => {
  const mode = (params.get('mode') ?? 'protocol') as ReadMode;
  const durationMs = Number(params.get('ms') ?? 4000);
  if (!self.crossOriginIsolated) throw new Error('page is not cross-origin isolated');
  const plan = MEMORY_PLANS['worker-shared'];
  const variant = VARIANTS[plan.variant];
  const module = await WebAssembly.compile(await (await fetch(variant.url)).arrayBuffer());
  const mem = plan.create(variant);
  const control = new SharedArrayBuffer(CONTROL.words * 4);
  const worker = new Worker(new URL('./frame-commit.worker.ts', import.meta.url), { type: 'module' });

  // Facades exist before the engine does (as in Three); attaching binds them to engine memory.
  const scene = new Scene();
  const group = Array.from({ length: GROUP_SIZE }, () => new Object3D());
  scene.add(...group);

  const ready = nextReply(worker);
  send(worker, { type: 'start', module, memory: mem.memory, control, mode });
  const reply = await ready;
  if (reply.type !== 'ready') throw new Error(`unexpected worker reply ${reply.type}`);
  const store = new RecordStore(mem, reply.addresses);
  const committer = new FrameCommitter(channelWords(mem.buffer, reply.addresses));
  if (prepareRoot(scene, store).length > 0) throw new Error('could not bind the group');
  const sets = [node(scene).rootSet!, store.globalSet];
  const commit = () => {
    const buffer = committer.begin();
    store.copyDirtyInto(buffer, sets);
    committer.publish(buffer);
  };
  const handles = group.map((o) => node(o).binding!.slot + 1);
  if (handles.some((h, i) => h !== handles[0]! + i)) throw new Error('group handles are not contiguous');
  commit();

  const done = nextReply(worker);
  send(worker, { type: 'go', first: handles[0]!, count: GROUP_SIZE });
  // The mutation loop never blocks or yields: it is main at its worst for the protocol.
  const t0 = performance.now();
  let value = 0;
  while (performance.now() - t0 < durationMs) {
    value += 1;
    // Reverse slot order: every record is its own copy run, which widens the window a broken protocol would tear in.
    for (let i = group.length - 1; i >= 0; i--) group[i]!.position.set(value, value, value);
    commit();
  }
  const mainMs = performance.now() - t0;
  Atomics.store(new Int32Array(control), CONTROL.stop, 1);
  const finished = await done;
  worker.terminate();
  if (finished.type !== 'done') throw new Error(`unexpected worker reply ${finished.type}`);
  return { mode, commits: committer.lastCommit, mainLastValue: value, mainMs, stats: finished.stats };
};
