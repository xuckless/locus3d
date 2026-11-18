// Boot test: the real renderer path (startRuntime via WebGPURenderer.init) in the requested mode. Checks init-once,
// the query instance's own stack and a read-only query; with ?expect=failure, checks that a failing engine rejects init.
import { OrthographicCamera } from '../../../js/src/cameras/OrthographicCamera.ts';
import { Query_Out } from '../../../js/src/abi/abi.ts';
import { Object3D } from '../../../js/src/core/Object3D.ts';
import { node } from '../../../js/src/core/object-state.ts';
import { WebGPURenderer } from '../../../js/src/renderers/WebGPURenderer.ts';
import type { RunMode } from '../../../js/src/runtime/modes.ts';
import { RealArray } from '../../../js/src/runtime/real.ts';
import { Scene } from '../../../js/src/scenes/Scene.ts';

export interface BootResult {
  mode: string;
  initCount: number;
  /** Query entry points' stack pointer after the calls, and the query instance's own stack top from the ABI. */
  querySp: number;
  queryStackTop: number;
  worldPosition: number[];
  presented: boolean;
}

export interface BootFailure {
  rejected: boolean;
  message: string;
  ms: number;
}

const handleOf = (o: Object3D) => (node(o).binding?.slot ?? -1) + 1;

const boot = async (mode: RunMode): Promise<BootResult> => {
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 32;
  document.body.append(canvas);
  const renderer = new WebGPURenderer({ canvas, locusMode: mode });
  await renderer.init();
  const rt = renderer._runtime!;
  const scene = new Scene();
  const a = new Object3D();
  const b = new Object3D();
  scene.position.set(100, 0, 0);
  a.position.set(1, 2, 3);
  b.position.set(10, 20, 30);
  a.add(b);
  scene.add(a);
  renderer.render(scene, new OrthographicCamera());
  await rt.presented();
  const q = rt.query;
  const ok = q.query_world_position(handleOf(b)) === 1;
  const out = new RealArray(rt.records.u8.buffer, rt.addresses.query_out + Query_Out.fields.values.offset, 3);
  return {
    mode: rt.mode,
    initCount: rt.records.u32[rt.addresses.engine_init_count / 4]!,
    querySp: Number(q.__stack_pointer.value),
    queryStackTop: rt.addresses.query_stack_top,
    worldPosition: ok ? Array.from(out) : [],
    presented: true,
  };
};

/** init() must reject (not hang) when the engine cannot start; resolves with how it failed. */
const bootExpectingFailure = async (mode: RunMode): Promise<BootFailure> => {
  const canvas = document.createElement('canvas');
  document.body.append(canvas);
  const t0 = performance.now();
  try {
    await new WebGPURenderer({ canvas, locusMode: mode }).init();
    return { rejected: false, message: 'init resolved', ms: performance.now() - t0 };
  } catch (e) {
    return { rejected: true, message: e instanceof Error ? e.message : String(e), ms: performance.now() - t0 };
  }
};

export const run = (params: URLSearchParams): Promise<BootResult | BootFailure> => {
  const mode = (params.get('mode') ?? 'worker-shared') as RunMode;
  return params.get('expect') === 'failure' ? bootExpectingFailure(mode) : boot(mode);
};
