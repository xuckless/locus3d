// Binding objects to engine slots: allocation (bind on the first render that reaches an object), node records, which
// root's dirty set an object's transform writes go to, and release of collected objects' slots.
import { CHUNK_SLOTS, Node_Flag, Object_Kind, Object_Node } from '../abi/abi.ts';
import { releaseKindFields } from '../objects/mesh-binding.ts';
import type { DirtySet } from '../runtime/dirty.ts';
import { OBJECT_GROUP } from '../runtime/record-kinds.ts';
import type { RecordStore } from '../runtime/records.ts';
import { writeRenderFields } from '../runtime/render-fields.ts';
import type { Object3D } from './Object3D.ts';
import { node, type ObjectBinding } from './object-state.ts';
import { rebind, type TransformStorage } from './transform-storage.ts';
import { expose, rootInfo } from './world-matrix.ts';

const TRANSFORM_GROUPS = [OBJECT_GROUP.position, OBJECT_GROUP.quaternion, OBJECT_GROUP.scale] as const;
const NODE = Object_Node.fields;
const IDENTITY = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

/** Frees the slot of a collected object: kind None and a new generation, so the engine drops its links. */
const release = (store: RecordStore, slot: number): void => {
  if (store.disposed) return;
  const address = store.liveAddress('object', slot, OBJECT_GROUP.node);
  releaseKindFields(store, address); // a mesh's geometry/material references and material-array List
  const at = address / 4;
  const u32 = store.u32;
  u32[at + NODE.kind.index] = Object_Kind.None;
  u32[at + NODE.generation.index] = u32[at + NODE.generation.index]! + 1;
  u32[at + NODE.parent.index] = 0;
  u32[at + NODE.flags.index] = 0;
  for (const g of TRANSFORM_GROUPS) store.clearDirty('object', slot, g);
  store.mark('object', slot, OBJECT_GROUP.node);
  store.allocators.object.release(slot);
};

/** One registry per store, so an entry's held value is just the slot (a small integer: no allocation per object). */
const registries = new WeakMap<RecordStore, FinalizationRegistry<number>>();
const registryOf = (store: RecordStore): FinalizationRegistry<number> => {
  let r = registries.get(store);
  if (r === undefined) {
    r = new FinalizationRegistry<number>((slot) => release(store, slot));
    registries.set(store, r);
  }
  return r;
};

/** The dirty set transform writes of objects under `root` go to in `store`. */
export const setOf = (root: Object3D, store: RecordStore): DirtySet => node(root).rootSet ?? store.orphanSet;

/** Node_Flag bits of `o`. */
const flagsOf = (o: Object3D): number => {
  const n = node(o);
  return (n.visible ? Node_Flag.Visible : 0)
    | (n.matrixAutoUpdate ? Node_Flag.Auto : 0)
    | (n.matrixWorldAutoUpdate === true ? Node_Flag.World_Auto : 0)
    | (!n.matrixAutoUpdate || n.pivot !== null ? Node_Flag.Local_From_Main : 0);
};

/** Rewrites `o`'s node record (kind, links, flags, kind fields) and marks it for the next commit. */
export const writeNode = (o: Object3D): void => {
  const b = node(o).binding;
  if (b === null) return;
  const { store } = b;
  const at = store.liveAddress('object', b.slot, OBJECT_GROUP.node);
  const u32 = store.u32;
  const w = at / 4;
  const parent = o.parent === null ? null : node(o.parent).binding;
  u32[w + NODE.kind.index] = Object_Kind[node(o).kind];
  u32[w + NODE.generation.index] = b.generation;
  u32[w + NODE.parent.index] = parent === null ? 0 : parent.slot + 1;
  u32[w + NODE.parent_generation.index] = parent === null ? 0 : parent.generation;
  u32[w + NODE.flags.index] = flagsOf(o);
  writeRenderFields(o, store, at);
  node(o).writeKindFields?.(o, store, at);
  store.mark('object', b.slot, OBJECT_GROUP.node);
};

/** Binds one unbound object to a new slot, keeping all its state. False if the pool has no free slot yet. */
const bindObject = (o: Object3D, store: RecordStore, set: DirtySet): boolean => {
  const slot = store.allocateSlot('object');
  if (slot === null) return false;
  const companion = store.companion('object', Math.floor(slot / CHUNK_SLOTS));
  const cell = slot % CHUNK_SLOTS;
  const nodeWord = store.liveAddress('object', slot, OBJECT_GROUP.node) / 4 + NODE.generation.index;
  const generation = store.u32[nodeWord] || 1;
  const binding: ObjectBinding = { store, slot, generation, dirty: companion.dirty, cell, set, exposed: false, copies: null, forceLocal: false };
  node(o).binding = binding;
  const real = store.real;
  const move = (f: object, group: number, count: number) =>
    rebind(f as TransformStorage, count, real, store.liveAddress('object', slot, group) / 8, companion.dirty, group * CHUNK_SLOTS + cell);
  move(o.position, OBJECT_GROUP.position, 3);
  move(o.quaternion, OBJECT_GROUP.quaternion, 4);
  move(o.scale, OBJECT_GROUP.scale, 3);
  // Bind-time records go with the global set: a catch-up commit (pool growth) may send them without the root's set.
  for (const g of TRANSFORM_GROUPS) {
    store.setHome(set, 'object', slot, g);
    store.markGlobal('object', slot, g);
  }
  writeNode(o);
  if (node(o).matrix !== null || node(o).matrixWorld !== null) {
    expose(o); // the engine starts from identity (fresh slot): send what differs from it
    binding.copies!.set(IDENTITY, 0);
    binding.copies!.set(IDENTITY, 16);
  }
  if ((!node(o).matrixAutoUpdate || node(o).pivot !== null) && binding.exposed) binding.forceLocal = true;
  registryOf(store).register(o, slot);
  for (const c of o.children) if (node(c).binding !== null) writeNode(c);
  return true;
};

/** Makes `set` the home of a bound object's transform records (pending changes move with them) and of its exposure. */
const retarget = (o: Object3D, set: DirtySet): void => {
  const b = node(o).binding!;
  if (b.set === set) return;
  for (const g of TRANSFORM_GROUPS) b.store.setHome(set, 'object', b.slot, g);
  if (b.exposed) {
    b.set.exposed.delete(o);
    set.exposed.add(o);
  }
  b.set = set;
};

/**
 * Binds every unbound object of `o`'s subtree into `store` and points every bound one at `set`. Returns false if
 * some object could not be bound yet (pool growth pending); bound ones stay bound.
 */
export const bindSubtree = (o: Object3D, store: RecordStore, set: DirtySet): boolean => {
  let complete = true;
  const stack = [o];
  for (let x = stack.pop(); x !== undefined; x = stack.pop()) {
    const b = node(x).binding;
    if (b === null) {
      if (!bindObject(x, store, set)) complete = false;
    } else {
      if (b.store !== store) throw new Error('locus3d: an object cannot be rendered by two renderers');
      retarget(x, set);
    }
    for (let i = x.children.length - 1; i >= 0; i--) stack.push(x.children[i]!); // slots in tree order
  }
  return complete;
};

/**
 * After `o` moved (added, removed, re-rooted): points its bound subtree at its new root's set and rewrites its node
 * record; if the new root is rendered and the subtree holds unbound objects, queues it for that root's next render.
 */
export const rehome = (o: Object3D): void => {
  const root = rootInfo(o).root as Object3D;
  let unbound = false;
  const stack = [o];
  for (let x = stack.pop(); x !== undefined; x = stack.pop()) {
    const b = node(x).binding;
    if (b === null) unbound = true;
    else retarget(x, setOf(root, b.store));
    for (const c of x.children) stack.push(c);
  }
  writeNode(o);
  const rendered = node(root).rootSet;
  if (unbound && rendered !== null) rendered.pendingBind.push(o);
};

/**
 * Render step: makes `root` a rendered root of `store` (binding its whole tree the first time) and binds the subtrees
 * queued since. Returns the subtrees that still hold unbound objects.
 */
export const prepareRoot = (root: Object3D, store: RecordStore): Object3D[] => {
  const n = node(root);
  if (n.rootSet === null) {
    n.rootSet = store.createSet();
    n.rootSet.pendingBind.push(root);
  }
  const set = n.rootSet;
  const queued = set.pendingBind as Object3D[];
  set.pendingBind = [];
  const incomplete: Object3D[] = [];
  for (const o of queued) {
    if (rootInfo(o).root !== root) continue; // moved elsewhere since; its new root queued it if needed
    if (!bindSubtree(o, store, set)) incomplete.push(o);
  }
  set.pendingBind.push(...incomplete);
  return incomplete;
};
