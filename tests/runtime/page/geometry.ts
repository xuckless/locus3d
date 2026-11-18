// Geometry data path test: attribute slots and GPU buffers are recycled when geometries are disposed or collected
// (create/render/drop churn keeps engine memory, slots and GPU buffers bounded), and the cost of uploading a large
// attribute (main-thread copy into staging, staging memory). Needs --js-flags=--expose-gc.
import { Pool_Kind } from '../../../js/src/abi/abi.ts';
import { OrthographicCamera } from '../../../js/src/cameras/OrthographicCamera.ts';
import { BufferAttribute } from '../../../js/src/core/BufferAttribute.ts';
import { BufferGeometry } from '../../../js/src/core/BufferGeometry.ts';
import { pendingCounts } from '../../../js/src/core/geometry-binding.ts';
import { MeshBasicMaterial } from '../../../js/src/materials/MeshBasicMaterial.ts';
import { Mesh } from '../../../js/src/objects/Mesh.ts';
import { WebGPURenderer } from '../../../js/src/renderers/WebGPURenderer.ts';
import type { RunMode } from '../../../js/src/runtime/modes.ts';
import { STAGING_BUDGET_BYTES } from '../../../js/src/runtime/uploads.ts';
import { Scene } from '../../../js/src/scenes/Scene.ts';

export interface GeometryResult {
  mode: string;
  baseline: { gpuBuffers: number; memoryMB: number };
  churn: {
    rounds: number; perRound: number; vertices: number;
    peakGpuBuffers: number; finalGpuBuffers: number; attributeHighWater: number; attributeChunks: number;
    memoryMB: number; pending: { geometries: number; sources: number; releases: number };
  };
  upload: { bytes: number; renders: number; copyMs: number; idleMs: number; stagingChunks: number; memoryMB: number };
}

declare const gc: (() => void) | undefined;

const MB = 1 << 20;
const tick = () => new Promise((r) => setTimeout(r, 0));

/** An indexed strip of `n` vertices (positions + Uint32 index), its own arrays. */
const strip = (n: number): BufferGeometry => {
  const positions = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) positions.set([(i % 2) * 0.1, Math.floor(i / 2) * 0.01, 0], i * 3);
  const index = new Uint32Array((n - 2) * 3);
  for (let i = 0; i < n - 2; i++) index.set([i, i + 1, i + 2], i * 3);
  return new BufferGeometry().setAttribute('position', new BufferAttribute(positions, 3)).setIndex(new BufferAttribute(index, 1));
};

export const run = async (params: URLSearchParams): Promise<GeometryResult> => {
  if (typeof gc !== 'function') throw new Error('geometry test needs --js-flags=--expose-gc');
  const mode = (params.get('mode') ?? 'worker-shared') as RunMode;
  const rounds = Number(params.get('rounds') ?? 300);
  const perRound = 40;
  const vertices = 1000;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 16;
  document.body.append(canvas);
  const renderer = new WebGPURenderer({ canvas, locusMode: mode });
  await renderer.init();
  const rt = renderer._runtime!;
  const memoryMB = () => rt.records.u8.buffer.byteLength / MB;
  const gpuBuffers = () => rt.query.probe_gpu_buffers();
  const material = new MeshBasicMaterial();
  const camera = new OrthographicCamera();
  const scene = new Scene();
  scene.add(new Mesh(strip(3), material));
  const frame = async () => {
    renderer.render(scene, camera);
    await rt.presented();
  };
  await frame();
  await frame();
  const baseline = { gpuBuffers: gpuBuffers(), memoryMB: memoryMB() };

  // Churn: every round renders fresh geometries, then drops them: half disposed, half only collected.
  let peakGpuBuffers = 0;
  for (let round = 0; round < rounds; round++) {
    let meshes: Mesh[] | null = Array.from({ length: perRound }, () => new Mesh(strip(vertices), material));
    scene.add(...meshes);
    await frame();
    await frame(); // worker mode may defer uploads until its staging has grown
    peakGpuBuffers = Math.max(peakGpuBuffers, gpuBuffers());
    scene.remove(...meshes);
    meshes.forEach((m, i) => { if (i % 2 === 0) m.geometry.dispose(); });
    meshes = null;
    gc();
    await tick(); // FinalizationRegistry callbacks run as tasks
    await frame();
  }
  for (let i = 0; i < 3; i++) {
    gc();
    await tick();
    await frame();
  }
  rt.records.refreshViews();
  const churn = {
    rounds, perRound, vertices, peakGpuBuffers, finalGpuBuffers: gpuBuffers(),
    attributeHighWater: rt.records.allocators.attribute.highWater, attributeChunks: rt.records.tables.chunkCount(Pool_Kind.Attribute),
    memoryMB: memoryMB(), pending: pendingCounts(rt.records),
  };

  // Upload cost: a 16 MB attribute rewritten and flagged every frame. render() copies it into staging on main.
  const big = strip(1 << 20); // 12 MB positions + 12 MB index once, then 12 MB per frame
  const position = big.getAttribute('position') as BufferAttribute;
  scene.add(new Mesh(big, material));
  await frame();
  await frame();
  const renders = 20;
  let copyMs = 0;
  let idleMs = 0;
  for (let i = 0; i < renders; i++) {
    position.needsUpdate = true;
    let t = performance.now();
    renderer.render(scene, camera);
    copyMs += performance.now() - t;
    await rt.presented();
    t = performance.now();
    renderer.render(scene, camera);
    idleMs += performance.now() - t;
    await rt.presented();
  }
  rt.records.refreshViews();
  const upload = {
    bytes: position.array.byteLength, renders, copyMs: copyMs / renders, idleMs: idleMs / renders,
    stagingChunks: rt.records.tables.chunkCount(Pool_Kind.Staging_0) + rt.records.tables.chunkCount(Pool_Kind.Staging_1),
    memoryMB: memoryMB(),
  };
  if (upload.bytes > STAGING_BUDGET_BYTES) throw new Error('upload test attribute must fit the staging budget');
  renderer.dispose();
  return { mode: rt.mode, baseline, churn, upload };
};
