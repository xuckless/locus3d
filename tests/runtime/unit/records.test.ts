// Record store, slot allocation and object binding (js/src/runtime/records.ts, pools.ts, js/src/core/object-binding.ts)
// over engine-shaped memory: slots and generations, dirty cells, homes and commit copy-out, binding that keeps detached state.
import { describe, expect, it } from 'vitest';
import { CHUNK_SLOTS, Commit_Buffer, Channel, MATRIX_LIST_CHUNK, Node_Flag, Object_Chunk, Object_Kind, Object_Node, Pool_Kind } from '../../../js/src/abi/abi.ts';
import { Object3D } from '../../../js/src/core/Object3D.ts';
import { prepareRoot } from '../../../js/src/core/object-binding.ts';
import { node } from '../../../js/src/core/object-state.ts';
import { DIRTY_CELLS } from '../../../js/src/runtime/dirty.ts';
import { OBJECT_GROUP } from '../../../js/src/runtime/record-kinds.ts';
import type { RecordStore } from '../../../js/src/runtime/records.ts';
import { Scene } from '../../../js/src/scenes/Scene.ts';
import { FAKE_ADDRESSES, fakeStore } from './fake-memory.ts';

const NODE = Object_Node.fields;
const slotOf = (o: Object3D) => node(o).binding!.slot;
const nodeWord = (store: RecordStore, o: Object3D, field: { index: number }) => store.u32[store.liveAddress('object', slotOf(o), OBJECT_GROUP.node) / 4 + field.index]!;
const live = (store: RecordStore, slot: number, group: number, count: number) => {
  const at = store.liveAddress('object', slot, group) / 8;
  return Array.from(store.real.subarray(at, at + count));
};
const snapshot = (store: RecordStore, buffer: number, slot: number, group: number, count: number) => {
  const chunk = store.companion('object', 0).base;
  const g = [Object_Chunk.fields.snap.offset][0]! + buffer * Object_Chunk.fields.snap.stride;
  const at = (chunk + g + (store.liveAddress('object', slot, group) - chunk - Object_Chunk.fields.live.offset)) / 8;
  return Array.from(store.real.subarray(at, at + count));
};
const dirtyBit = (store: RecordStore, buffer: number, slot: number, group: number) => {
  const chunk = store.companion('object', 0).base;
  const bits = chunk + Object_Chunk.fields.dirty.offset + buffer * Object_Chunk.fields.dirty.stride + group * (CHUNK_SLOTS / 8);
  return (store.u32[bits / 4 + (slot >>> 5)]! >>> (slot & 31)) & 1;
};

describe('slot allocation', () => {
  it('hands out slots in order, keeps a spare chunk requested, and reuses released slots', () => {
    const { store } = fakeStore({ sync: false });
    let requests = 0;
    store.onRequest = () => { requests++; };
    expect(store.allocateSlot('object')).toBe(0);
    expect(store.tables.wanted(Pool_Kind.Object)).toBe(2); // one in use, one spare
    expect(requests).toBe(1);
    expect(store.allocateSlot('object')).toBe(1);
    store.allocators.object.release(0);
    expect(store.allocateSlot('object')).toBe(0);
  });

  it('returns null (never blocks) when the published chunks are full, until the engine grows the pool', () => {
    const { store, engine } = fakeStore({ sync: false });
    for (let i = 0; i < CHUNK_SLOTS; i++) expect(store.allocateSlot('object')).toBe(i);
    expect(store.allocateSlot('object')).toBeNull();
    engine.grow();
    expect(store.allocateSlot('object')).toBe(CHUNK_SLOTS);
  });
});

describe('dirty sets and commit copy-out', () => {
  it('copies runs of dirty records of the committed sets into a snapshot, sets their bits, and keeps other homes dirty', () => {
    const { store } = fakeStore();
    const a = store.createSet();
    const b = store.createSet();
    for (let s = 0; s < 6; s++) expect(store.allocateSlot('object')).toBe(s);
    for (let s = 0; s < 6; s++) store.real.set([s, s + 0.5, -s], store.liveAddress('object', s, OBJECT_GROUP.position) / 8);
    for (let s = 0; s < 6; s++) store.setHome(a, 'object', s, OBJECT_GROUP.position);
    for (const s of [1, 2, 3, 5]) store.mark('object', s, OBJECT_GROUP.position);
    store.setHome(b, 'object', 3, OBJECT_GROUP.position); // moved to b: its change goes with b
    store.copyDirtyInto(1, [a]);
    expect(snapshot(store, 1, 2, OBJECT_GROUP.position, 3)).toEqual([2, 2.5, -2]);
    expect([0, 1, 2, 3, 4, 5].map((s) => dirtyBit(store, 1, s, OBJECT_GROUP.position))).toEqual([0, 1, 1, 0, 0, 1]);
    expect(store.isDirty('object', 2, OBJECT_GROUP.position)).toBe(false);
    expect(store.isDirty('object', 3, OBJECT_GROUP.position)).toBe(true);
    expect(store.snapshotAddress('object', 2, OBJECT_GROUP.position)).toBe(store.liveAddress('object', 2, OBJECT_GROUP.position) - Object_Chunk.fields.live.offset + Object_Chunk.fields.snap.offset + Object_Chunk.fields.snap.stride);
    store.copyDirtyInto(0, [b]);
    expect(dirtyBit(store, 0, 3, OBJECT_GROUP.position)).toBe(1);
    expect(store.isDirty('object', 3, OBJECT_GROUP.position)).toBe(false);
  });

  it('sends bind-time records with the global set, and scans only flagged blocks across chunks', () => {
    const { store } = fakeStore();
    const a = store.createSet();
    const far = CHUNK_SLOTS + 70; // second chunk, second block
    for (let s = 0; s <= far; s++) expect(store.allocateSlot('object')).toBe(s);
    for (const s of [4, far]) {
      store.setHome(a, 'object', s, OBJECT_GROUP.scale);
      store.real.set([s, 1, 2], store.liveAddress('object', s, OBJECT_GROUP.scale) / 8);
    }
    store.markGlobal('object', 4, OBJECT_GROUP.scale);
    store.mark('object', far, OBJECT_GROUP.scale);
    store.copyDirtyInto(0, [store.globalSet]);
    expect(store.isDirty('object', 4, OBJECT_GROUP.scale)).toBe(false); // bind-time: global
    expect(store.isDirty('object', far, OBJECT_GROUP.scale)).toBe(true); // home a: not committed by the global set
    expect(dirtyBit(store, 0, 4, OBJECT_GROUP.scale)).toBe(1);
    store.copyDirtyInto(1, [a, store.globalSet]);
    expect(store.isDirty('object', far, OBJECT_GROUP.scale)).toBe(false);
    const at = store.snapshotAddress('object', far, OBJECT_GROUP.scale) / 8;
    expect(Array.from(store.real.subarray(at, at + 3))).toEqual([far, 1, 2]);
    const c = store.companion('object', 1);
    expect(c.dirty.subarray(DIRTY_CELLS).every((f) => f === 0)).toBe(true); // block flags cleared once committed
  });

  it('appends matrix entries until the list is full, then asks for another list chunk', () => {
    const { store } = fakeStore({ sync: false });
    let requests = 0;
    store.onRequest = () => { requests++; };
    const buffer = FAKE_ADDRESSES.channel + Channel.fields.buffers.offset;
    for (let i = 0; i < MATRIX_LIST_CHUNK; i++) expect(store.appendMatrix(0, buffer, 7, 1, 1, new Array(16).fill(i))).toBe(true);
    expect(store.appendMatrix(0, buffer, 7, 1, 1, new Array(16).fill(0))).toBe(false);
    expect(requests).toBe(1);
    expect(store.u32[(buffer + Commit_Buffer.fields.matrix_count.offset) / 4]).toBe(MATRIX_LIST_CHUNK);
  });
});

describe('object binding', () => {
  it('keeps detached state, writes node records with links and flags, and marks bind-time records globally', () => {
    const { store } = fakeStore();
    const scene = new Scene();
    const child = new Object3D();
    child.position.set(1, 2, 3);
    child.quaternion.set(0, 0, 0.6, 0.8);
    child.scale.set(4, 5, 6);
    child.visible = false;
    child.matrixAutoUpdate = false;
    scene.add(child);
    expect(prepareRoot(scene, store)).toEqual([]);
    const s = slotOf(child);
    expect(live(store, s, OBJECT_GROUP.position, 3)).toEqual([1, 2, 3]);
    expect(live(store, s, OBJECT_GROUP.quaternion, 4)).toEqual([0, 0, 0.6, 0.8]);
    expect(live(store, s, OBJECT_GROUP.scale, 3)).toEqual([4, 5, 6]);
    expect(child.position.x).toBe(1);
    // Bound facades keep three's observable shape (own enumerable keys, JSON, spread).
    expect(Object.keys(child.position)).toEqual(['x', 'y', 'z']);
    expect(JSON.stringify(child.scale)).toBe('{"x":4,"y":5,"z":6}');
    expect({ ...child.quaternion }).toMatchObject({ isQuaternion: true, _x: 0, _y: 0, _z: 0.6, _w: 0.8 });
    expect(nodeWord(store, child, NODE.kind)).toBe(Object_Kind.Object);
    expect(nodeWord(store, scene, NODE.kind)).toBe(Object_Kind.Scene);
    expect(nodeWord(store, child, NODE.parent)).toBe(slotOf(scene) + 1);
    expect(nodeWord(store, child, NODE.generation)).toBe(1);
    expect(nodeWord(store, child, NODE.flags)).toBe(Node_Flag.World_Auto | Node_Flag.Local_From_Main | Node_Flag.Frustum_Culled);
    expect(node(child).binding!.forceLocal).toBe(false); // matrices never materialized: identity on both sides
    expect(store.isDirty('object', s, OBJECT_GROUP.position)).toBe(true);
  });

  it('routes transform writes to the root set, and moves them to the orphan set when removed', () => {
    const { store } = fakeStore();
    const scene = new Scene();
    const child = new Object3D();
    scene.add(child);
    prepareRoot(scene, store);
    store.copyDirtyInto(0, [store.globalSet]);
    const set = node(scene).rootSet!;
    const s = slotOf(child);
    const cell = store.cell(s, OBJECT_GROUP.position);
    expect(store.isDirty('object', s, OBJECT_GROUP.position)).toBe(false);
    child.position.x = 9;
    expect(store.isDirty('object', s, OBJECT_GROUP.position)).toBe(true);
    expect(store.companion('object', 0).home[cell]).toBe(set.index);
    scene.remove(child);
    expect(store.companion('object', 0).home[cell]).toBe(store.orphanSet.index);
    expect(nodeWord(store, child, NODE.parent)).toBe(0);
    store.copyDirtyInto(1, [set, store.globalSet]);
    expect(store.isDirty('object', s, OBJECT_GROUP.position)).toBe(true); // orphaned: waits for its next root
  });

  it('binds objects added to a rendered root on its next render, and queues them while the pool is full', () => {
    const { store, engine } = fakeStore({ sync: false });
    const scene = new Scene();
    prepareRoot(scene, store);
    for (let i = 0; i < CHUNK_SLOTS - 1; i++) scene.add(new Object3D());
    expect(prepareRoot(scene, store)).toEqual([]);
    const late = new Object3D();
    scene.add(late);
    expect(prepareRoot(scene, store)).toEqual([late]);
    expect(node(late).binding).toBeNull();
    engine.grow();
    expect(prepareRoot(scene, store)).toEqual([]);
    expect(slotOf(late)).toBe(CHUNK_SLOTS);
  });
});
