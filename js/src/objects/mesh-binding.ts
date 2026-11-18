// A mesh's node-record fields (geometry handle; material handle, or the List of a material array) and the references
// they hold: every write retains what the record now names and drops what it named before, and a collected mesh's
// slot release drops its references and frees its material-array List. Material and geometry records are freed once
// nothing names them and they were disposed or collected (material-binding.ts, geometry-binding.ts).
import { Node_Flag, Object_Node } from '../abi/abi.ts';
import type { BufferGeometry } from '../core/BufferGeometry.ts';
import { attachGeometry, releaseGeometryRef, retainGeometry } from '../core/geometry-binding.ts';
import { Object3D } from '../core/Object3D.ts';
import type { Material } from '../materials/Material.ts';
import { attachMaterial, releaseMaterialRef, retainMaterial } from '../renderers/material-binding.ts';
import { registerRenderCallbacks } from '../renderers/render-callbacks.ts';
import { listValue, readList, releaseList, writeList } from '../runtime/lists.ts';
import type { RecordStore } from '../runtime/records.ts';
import { warnOnce } from '../utils.ts';

const NODE = Object_Node.fields;

/** Mesh subclasses the engine cannot draw yet (their geometry handle stays 0); the value names the TODO phase. */
const NOT_DRAWN: readonly (readonly [flag: string, phase: string])[] = [
  ['isInstancedMesh', 'Phase 4 (instancing)'],
  ['isSkinnedMesh', 'Phase 4 (skinning)'],
  ['isBatchedMesh', 'Phase 4 (batching)'],
];

/** The fields of a mesh this file reads. */
interface MeshLike extends Object3D {
  geometry: BufferGeometry;
  material: Material | Material[];
}

/** Per mesh: the List handles of its material array as last written (material-array meshes only). */
const materialLists = new WeakMap<object, number[]>();

/** Material handles the record at word `w` names, given its material-array List (undefined: a single material). */
const namedMaterials = (store: RecordStore, w: number, list: readonly number[] | undefined): number[] =>
  list === undefined ? [store.u32[w + NODE.material.index]!] : list.map((h) => listValue(store, h));

/** Writes a mesh's kind fields into the live node record at byte address `at` (NodeState.writeKindFields of Mesh). */
export const writeMeshKindFields = (mesh: MeshLike, store: RecordStore, at: number): void => {
  const u32 = store.u32;
  const w = at / 4;
  if (mesh.onBeforeRender !== Object3D.prototype.onBeforeRender || mesh.onAfterRender !== Object3D.prototype.onAfterRender) registerRenderCallbacks(mesh);
  const previousList = materialLists.get(mesh);
  const oldGeometry = u32[w + NODE.geometry.index]!;
  const oldMaterials = namedMaterials(store, w, previousList);
  let geometry = 0;
  let materials: number[] = [];
  let materialField = 0;
  const unsupported = NOT_DRAWN.find(([flag]) => (mesh as unknown as Record<string, unknown>)[flag] === true);
  const material = mesh.material;
  if (unsupported !== undefined) {
    warnOnce(`locus3d: ${mesh.type} is not rendered yet (${unsupported[1]})`);
  } else {
    geometry = attachGeometry(mesh.geometry, store);
    materials = (Array.isArray(material) ? material : [material]).map((m) => (m === undefined || m === null ? 0 : attachMaterial(m, store)));
  }
  if (unsupported === undefined && Array.isArray(material)) {
    const list = writeList(store, previousList ?? [], materials.map((h) => [0, 0, h] as const));
    materialLists.set(mesh, list);
    materialField = list[0] ?? 0;
    u32[w + NODE.flags.index]! |= Node_Flag.Material_Array;
  } else {
    releaseList(store, previousList ?? []);
    materialLists.delete(mesh);
    materialField = materials[0] ?? 0;
  }
  u32[w + NODE.geometry.index] = geometry;
  u32[w + NODE.material.index] = materialField;
  // Retain before releasing, so a handle named before and after never reaches zero in between.
  retainGeometry(store, geometry);
  for (const h of materials) retainMaterial(store, h);
  releaseGeometryRef(store, oldGeometry);
  for (const h of oldMaterials) releaseMaterialRef(store, h);
};

/** Slot release of a collected object (object-binding.ts): drops a mesh record's references and frees its List. */
export const releaseKindFields = (store: RecordStore, at: number): void => {
  const u32 = store.u32;
  const w = at / 4;
  const geometry = u32[w + NODE.geometry.index]!;
  const head = u32[w + NODE.material.index]!;
  const isArray = (u32[w + NODE.flags.index]! & Node_Flag.Material_Array) !== 0;
  u32[w + NODE.geometry.index] = 0;
  u32[w + NODE.material.index] = 0;
  releaseGeometryRef(store, geometry);
  if (!isArray) {
    releaseMaterialRef(store, head);
    return;
  }
  const list = readList(store, head);
  for (const h of list) releaseMaterialRef(store, listValue(store, h));
  releaseList(store, list);
};
