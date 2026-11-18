// One render() on main: prepares the scene and camera roots (binding new objects), runs three's matrix updates the
// way the renderer does (the scene's deferred, see core/world-matrix.ts), runs the pre-commit hooks, syncs materials,
// and fills and publishes one commit buffer (records, uploads, frame record).
import { Alpha_Mode, Commit_Buffer, Facade, Fog_Kind, Frame_Flag, Output_Transfer, Frame_Record, Matrix_Role, MAX_UPDATE_ROOTS, Pool_Kind } from '../abi/abi.ts';
import type { Camera } from '../cameras/Camera.ts';
import { flushGeometry } from '../core/geometry-binding.ts';
import { prepareRoot } from '../core/object-binding.ts';
import { node, rawElements } from '../core/object-state.ts';
import type { Object3D } from '../core/Object3D.ts';
import { runUpdateHooksUnder } from '../core/update-hooks.ts';
import { commitExposed, deferUpdate, PIVOTS, rootOf, settle, settleSubtree } from '../core/world-matrix.ts';
import type { Material } from '../materials/Material.ts';
import type { Runtime } from '../runtime/runtime.ts';
import { attachMaterial, syncMaterials } from './material-binding.ts';

/** Frame record values that do not come from the scene or camera objects (the renderer facade fills them). */
export interface FrameParams {
  width: number;
  height: number;
  facade: number;
  output: number;
  alphaMode: number;
  samples: number;
  /** Frame_Flag bits. */
  flags: number;
  clearColor: [number, number, number, number];
  clearDepth: number;
  clearStencil: number;
  /** Device pixels, origin top-left. */
  viewport: [number, number, number, number];
  scissor: [number, number, number, number];
  fog: number;
  fogColor: [number, number, number, number];
  fogParams: [number, number, number, number];
  overrideMaterial: Material | null;
}

/** Frame parameters of an empty 1x1 frame (tests and benchmarks drive FrameCommit with these). */
export const defaultFrameParams = (): FrameParams => ({
  width: 1, height: 1, facade: Facade.WebGPU, output: Output_Transfer.SRGB, alphaMode: Alpha_Mode.Opaque, samples: 1, flags: 0,
  clearColor: [0, 0, 0, 1], clearDepth: 1, clearStencil: 0, viewport: [0, 0, 1, 1], scissor: [0, 0, 1, 1],
  fog: Fog_Kind.None, fogColor: [0, 0, 0, 0], fogParams: [0, 0, 0, 0], overrideMaterial: null,
});

const NO_HOOKS: RenderHooks = { beforeCommit: () => {} };

/** Steps a render runs on main between the matrix updates and the commit, and after publishing (renderer callbacks). */
export interface RenderHooks {
  /** After matrices are current, before records are copied: onBeforeRender callbacks. */
  beforeCommit(): void;
}

/** What a catch-up commit (after pool growth) repeats. */
interface LastFrame {
  scene: Object3D;
  camera: Camera;
  params: FrameParams;
}

const handleOf = (o: Object3D): [number, number] => {
  const b = node(o).binding;
  return b === null ? [0, 0] : [b.slot + 1, b.generation];
};

const writeFrame = (rt: Runtime, buffer: number, frame: LastFrame, updated: Object3D | null): void => {
  const { u32, f32 } = rt.records;
  const base = rt.bufferAddress(buffer);
  const f = Frame_Record.fields;
  const at = base + Commit_Buffer.fields.frame.offset;
  const p = frame.params;
  const camera = frame.camera;
  const [scene, sceneGeneration] = handleOf(frame.scene);
  const [cameraHandle, cameraGeneration] = handleOf(camera);
  const word = (field: { offset: number }) => (at + field.offset) / 4;
  u32[word(f.scene)] = scene;
  u32[word(f.scene_generation)] = sceneGeneration;
  u32[word(f.camera)] = cameraHandle;
  u32[word(f.camera_generation)] = cameraGeneration;
  u32[word(f.width)] = p.width;
  u32[word(f.height)] = p.height;
  u32[word(f.facade)] = p.facade;
  u32[word(f.output)] = p.output;
  u32[word(f.alpha_mode)] = p.alphaMode;
  u32[word(f.coordinate_system)] = camera.coordinateSystem ?? 0;
  u32[word(f.flags)] = p.flags | (camera.reversedDepth ? Frame_Flag.Reversed_Depth : 0);
  u32[word(f.samples)] = p.samples;
  u32[word(f.camera_layers)] = camera.layers.mask;
  u32[word(f.override_material)] = p.overrideMaterial === null ? 0 : attachMaterial(p.overrideMaterial, rt.records);
  u32[word(f.fog)] = p.fog;
  u32[word(f.clear_stencil)] = p.clearStencil;
  f32.set(p.clearColor, word(f.clear_color));
  f32.set(p.viewport, word(f.viewport));
  f32.set(p.scissor, word(f.scissor));
  f32.set(p.fogColor, word(f.fog_color));
  f32.set(p.fogParams, word(f.fog_params));
  f32[word(f.clear_depth)] = p.clearDepth;
  // Scene-graph tests drive FrameCommit with a plain Object3D as the camera: its matrices stay zero (nothing drawn).
  if (camera.isCamera === true) {
    const real = new Float64Array(rt.records.u8.buffer);
    real.set(rawElements(camera.projectionMatrix), (at + f.projection.offset) / 8);
    real.set(rawElements(camera.matrixWorldInverse), (at + f.view.offset) / 8);
  }
  if (updated === null || scene === 0) return;
  // A merged buffer keeps the roots it already names; when full, the newest root replaces the last entry.
  const count = (base + Commit_Buffer.fields.update_count.offset) / 4;
  const roots = (base + Commit_Buffer.fields.update_roots.offset) / 4;
  const generations = (base + Commit_Buffer.fields.update_generations.offset) / 4;
  const n = u32[count]!;
  for (let i = 0; i < n; i++) if (u32[roots + i] === scene && u32[generations + i] === sceneGeneration) return;
  const i = Math.min(n, MAX_UPDATE_ROOTS - 1);
  u32[roots + i] = scene;
  u32[generations + i] = sceneGeneration;
  u32[count] = i + 1;
};

/** Settles a pivot object and sends its local matrix (the engine cannot compose a pivot). */
const sendLocal = (rt: Runtime, buffer: number, o: Object3D): void => {
  settle(o);
  const n = node(o);
  if (n.binding === null || n.matrix === null) return;
  rt.records.appendMatrix(buffer, rt.bufferAddress(buffer), n.binding.slot, n.binding.generation, Matrix_Role.Local, rawElements(n.matrix));
};

/**
 * A camera outside the scene: only its matrixWorld matters to the engine. Its root's records are not committed here
 * (they belong to that root's own renders, which its deferred matrices depend on, see world-matrix.ts).
 */
const sendCameraWorld = (rt: Runtime, buffer: number, camera: Object3D): void => {
  const n = node(camera);
  if (n.binding === null) return;
  settle(camera);
  const world = n.matrixWorld === null ? IDENTITY : rawElements(n.matrixWorld);
  rt.records.appendMatrix(buffer, rt.bufferAddress(buffer), n.binding.slot, n.binding.generation, Matrix_Role.World, world);
};

const IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

/** Renders frames for one runtime; holds what a catch-up commit needs. */
export class FrameCommit {
  #last: LastFrame | null = null;
  #catchUpScheduled = false;

  constructor(private readonly rt: Runtime) {}

  render(scene: Object3D, camera: Camera, params: FrameParams, hooks: RenderHooks = NO_HOOKS): void {
    const { rt } = this;
    const store = rt.records;
    const frame = { scene, camera, params };
    this.#last = frame;
    const sceneRoot = rootOf(scene);
    const cameraRoot = rootOf(camera);
    const incomplete = prepareRoot(sceneRoot, store);
    if (cameraRoot !== sceneRoot) incomplete.push(...prepareRoot(cameraRoot, store));

    // three's Renderer.render: scene first, then a parentless camera.
    let updated: Object3D | null = null;
    if (scene.matrixWorldAutoUpdate === true) {
      if (scene.parent === null) {
        runUpdateHooksUnder(scene, 'before'); // override bodies that write transforms (core/update-hooks.ts)
        deferUpdate(scene);
        updated = scene;
      } else {
        scene.updateMatrixWorld();
      }
    }
    if (camera.parent === null && camera.matrixWorldAutoUpdate === true) camera.updateMatrixWorld();

    const buffer = rt.beginCommit();
    flushGeometry(store, buffer, rt.bufferAddress(buffer)); // geometry records and uploads, before the records are copied
    const set = node(sceneRoot).rootSet!;
    store.copyDirtyInto(buffer, [set, store.globalSet]);
    // Before anything under the scene settles: exposure copies taken before this render are not values at its epoch.
    commitExposed(set, store, buffer, rt.bufferAddress(buffer), updated);
    if (cameraRoot !== sceneRoot) sendCameraWorld(rt, buffer, camera);
    if (updated !== null) {
      // Settled now rather than lazily (see world-matrix.ts DESIGN): pivots and objects without slots yet.
      for (const o of PIVOTS) if (rootOf(o) === updated) sendLocal(rt, buffer, o);
      for (const o of incomplete) settleSubtree(o);
      // three's scene update runs the updateMatrixWorld overrides (camera inverses, bind matrices, helpers, audio);
      // the deferred one runs their registered bodies instead.
      runUpdateHooksUnder(updated, 'after');
    }
    // Matrices are current now (as after three's updateMatrixWorld): onBeforeRender, then materials and the global
    // records the callbacks may have changed go into the same commit. Transforms written by callbacks wait for the
    // next commit of their root (their snapshot must stay this render's value, see world-matrix.ts).
    hooks.beforeCommit();
    if (params.overrideMaterial !== null) attachMaterial(params.overrideMaterial, store);
    syncMaterials(store);
    store.copyDirtyInto(buffer, [store.globalSet]);
    writeFrame(rt, buffer, frame, updated);
    rt.publish(buffer);
    if (incomplete.length > 0) this.#scheduleCatchUp();
  }

  /** Once the engine has grown the object pool, binds what is still unbound and sends it (no matrix updates). */
  #scheduleCatchUp(): void {
    if (this.#catchUpScheduled) return;
    if (this.rt.mode !== 'worker-shared') {
      console.error('locus3d: engine memory exhausted; some objects are not drawn');
      return;
    }
    this.#catchUpScheduled = true;
    const tables = this.rt.records.tables;
    void this.rt.poolGrown(Pool_Kind.Object, tables.chunkCount(Pool_Kind.Object)).then(() => {
      this.#catchUpScheduled = false;
      const last = this.#last;
      if (last === null || this.rt.state !== 'ready') return;
      this.#catchUp(last);
    });
  }

  #catchUp(frame: LastFrame): void {
    const { rt } = this;
    const store = rt.records;
    const sceneRoot = rootOf(frame.scene);
    const cameraRoot = rootOf(frame.camera);
    const incomplete = prepareRoot(sceneRoot, store);
    if (cameraRoot !== sceneRoot) incomplete.push(...prepareRoot(cameraRoot, store));
    syncMaterials(store);
    const buffer = rt.beginCommit();
    flushGeometry(store, buffer, rt.bufferAddress(buffer));
    store.copyDirtyInto(buffer, [store.globalSet]);
    commitExposed(node(sceneRoot).rootSet!, store, buffer, rt.bufferAddress(buffer), null);
    if (cameraRoot !== sceneRoot) sendCameraWorld(rt, buffer, frame.camera);
    writeFrame(rt, buffer, frame, null);
    rt.publish(buffer);
    if (incomplete.length > 0) this.#scheduleCatchUp();
  }
}
