// Memory test: a small scene keeps the engine small (pools start at one chunk and grow with use), creating and
// removing 1M objects in batches (references dropped, slots released through FinalizationRegistry) stays bounded, and
// churn of meshes with material arrays, fresh materials and fresh geometries (disposed, collected, or disposed while
// still used and then replaced) keeps the material, geometry and List pools and engine memory bounded.
// Needs --js-flags=--expose-gc so collection (and hence slot release) happens on demand.
import { Pool_Kind } from '../../../js/src/abi/abi.ts';
import { OrthographicCamera } from '../../../js/src/cameras/OrthographicCamera.ts';
import { BufferAttribute } from '../../../js/src/core/BufferAttribute.ts';
import { BufferGeometry } from '../../../js/src/core/BufferGeometry.ts';
import { geometryCounts } from '../../../js/src/core/geometry-binding.ts';
import type { Material } from '../../../js/src/materials/Material.ts';
import { MeshBasicMaterial } from '../../../js/src/materials/MeshBasicMaterial.ts';
import { Mesh } from '../../../js/src/objects/Mesh.ts';
import { materialCounts } from '../../../js/src/renderers/material-binding.ts';
import { WebGPURenderer } from '../../../js/src/renderers/WebGPURenderer.ts';
import type { RunMode } from '../../../js/src/runtime/modes.ts';
import { Scene } from '../../../js/src/scenes/Scene.ts';

export interface MemoryResult {
  mode: string;
  small: { objects: number; objectChunks: number; memoryMB: number };
  churn: { created: number; batch: number; objectChunks: number; memoryMB: number; highWater: number; peakChunks: number };
  records: {
    rounds: number; perRound: number;
    before: RecordCounts; after: RecordCounts;
    materialHighWater: number; geometryHighWater: number; listHighWater: number; memoryMB: number; beforeMemoryMB: number;
  };
}

/** Material and geometry records in use. */
interface RecordCounts { materials: number; geometries: number }

declare const gc: (() => void) | undefined;

const MB = 1 << 20;
const tick = () => new Promise((r) => setTimeout(r, 0));

export const run = async (params: URLSearchParams): Promise<MemoryResult> => {
  if (typeof gc !== 'function') throw new Error('memory test needs --js-flags=--expose-gc');
  const mode = (params.get('mode') ?? 'worker-shared') as RunMode;
  const total = Number(params.get('objects') ?? 1_000_000);
  const batch = 20_000;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 16;
  document.body.append(canvas);
  const renderer = new WebGPURenderer({ canvas, locusMode: mode });
  await renderer.init();
  const rt = renderer._runtime!;
  const memoryBytes = () => rt.records.u8.buffer.byteLength;
  const chunks = () => rt.records.tables.chunkCount(Pool_Kind.Object);
  const geometry = new BufferGeometry().setAttribute('position', new BufferAttribute(new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]), 3));
  const material = new MeshBasicMaterial();
  const camera = new OrthographicCamera();

  const scene = new Scene();
  for (let i = 0; i < 10; i++) scene.add(new Mesh(geometry, material));
  renderer.render(scene, camera);
  await rt.presented();
  rt.records.refreshViews();
  const small = { objects: 12, objectChunks: chunks(), memoryMB: memoryBytes() / MB };

  let peakChunks = 0;
  for (let created = 0; created < total; created += batch) {
    let meshes: Mesh[] | null = Array.from({ length: batch }, () => new Mesh(geometry, material));
    scene.add(...meshes);
    renderer.render(scene, camera);
    await rt.presented();
    scene.remove(...meshes);
    renderer.render(scene, camera);
    meshes = null;
    gc();
    await tick(); // FinalizationRegistry callbacks run as tasks
    await rt.presented();
    peakChunks = Math.max(peakChunks, chunks());
  }
  rt.records.refreshViews();
  const churn = {
    created: total, batch, objectChunks: chunks(), memoryMB: memoryBytes() / MB,
    highWater: rt.records.allocators.object.highWater, peakChunks,
  };
  const records = await recordChurn(renderer, scene, camera, material, Number(params.get('rounds') ?? 200));
  renderer.dispose();
  return { mode: rt.mode, small, churn, records };
};

const PER_ROUND = 60;

/** A two-group triangle pair with its own arrays (fresh attribute, geometry and List slots). */
const twoGroups = (): BufferGeometry => {
  const g = new BufferGeometry().setAttribute('position', new BufferAttribute(new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 0, 0, -1, 0]), 3));
  g.addGroup(0, 3, 0);
  g.addGroup(3, 3, 1);
  return g;
};

/**
 * Rounds of PER_ROUND meshes, each with a fresh geometry and a fresh two-material array, rendered and dropped. A third
 * of them dispose geometry and materials first, a third are only collected, a third dispose their materials while the
 * mesh still uses them and then switch it to a shared single material (the records are freed by that switch).
 */
const recordChurn = async (renderer: WebGPURenderer, scene: Scene, camera: OrthographicCamera, shared: MeshBasicMaterial, rounds: number) => {
  const rt = renderer._runtime!;
  const store = rt.records;
  const counts = (): RecordCounts => ({ materials: materialCounts(store).attached, geometries: geometryCounts(store).records });
  const settle = async () => {
    for (let i = 0; i < 3; i++) {
      gc!();
      await tick();
      renderer.render(scene, camera);
      await rt.presented();
    }
  };
  await settle();
  store.refreshViews();
  const before = counts();
  const beforeMemoryMB = store.u8.buffer.byteLength / MB;
  for (let round = 0; round < rounds; round++) {
    let meshes: Mesh[] | null = Array.from({ length: PER_ROUND }, () => new Mesh(twoGroups(), [new MeshBasicMaterial(), new MeshBasicMaterial()]));
    scene.add(...meshes);
    renderer.render(scene, camera);
    await rt.presented();
    scene.remove(...meshes);
    meshes.forEach((m, i) => {
      const materials = m.material as Material[];
      if (i % 3 === 0) {
        m.geometry.dispose();
        for (const x of materials) x.dispose();
      } else if (i % 3 === 2) {
        for (const x of materials) x.dispose();
        m.material = shared;
      }
    });
    meshes = null;
    gc!();
    await tick(); // FinalizationRegistry callbacks run as tasks
    renderer.render(scene, camera);
    await rt.presented();
  }
  await settle();
  store.refreshViews();
  return {
    rounds, perRound: PER_ROUND, before, after: counts(),
    materialHighWater: store.allocators.material.highWater, geometryHighWater: store.allocators.geometry.highWater,
    listHighWater: store.allocators.list.highWater, memoryMB: store.u8.buffer.byteLength / MB, beforeMemoryMB,
  };
};
