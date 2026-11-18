// Binding geometries and their attribute data to the engine: geometry records, attribute slots, uploads, release on
// dispose()/collection, and the per-render flush that turns pending changes into one commit's records and uploads.
//
// DESIGN (vertex and index data path)
// - The facade keeps three's data model: `attribute.array` is whatever typed array the user (or a loader) gave it, in
//   ordinary JS memory, read and written directly; `attr.array === theArrayIPassed` always holds. No copy of it lives
//   in engine memory between frames.
// - The GPU holds the only other copy: one buffer per data source (a BufferAttribute, or an InterleavedBuffer shared by
//   its interleaved attributes), keyed by an Attribute pool slot (handle + generation, see tools/layout/schema.ts).
// - Data reaches the GPU the way three's renderer uploads it, at render time: a source whose `version` is newer than
//   what was uploaded (or that was never uploaded) is copied, during render(), into the staging chunks of the commit
//   buffer being written: the whole array on first use or when its byte length changed, otherwise only its
//   `updateRanges` (then cleared, as three does), widened to 4-byte bounds. The commit's upload list tells the engine
//   which GPU buffer and offset each staged piece goes to; the engine writes them while it owns the buffer and the
//   staging is reused by the next commit through that buffer. `onUploadCallback` runs right after the copy, so
//   `onUpload(disposeArray)`-style code may drop the array as in three.
// - Cost: the copy is one memcpy per range (Uint8Array.set) on main during render(); persistent memory is the GPU
//   buffer only. Staging (engine memory, which never shrinks) is bounded per commit buffer by STAGING_BUDGET_BYTES
//   (runtime/uploads.ts): sources beyond it wait for the next commit, so a load larger than the budget appears over
//   several frames. Only the engine instance grows memory; main asks for staging chunks and, in worker mode, defers a
//   source that does not fit until the engine has grown (never blocks).
// - Change detection costs nothing per frame: `version`/`count` of sources and `index`/`attributes`/`groups`/`drawRange`
//   of geometries are own accessors whose setters queue the bound facade here; render() flushes only the queues.
// - Lifetime: geometry 'dispose' (and attribute 'dispose') release the GPU buffers and attribute slots, as three's
//   renderer does on those events. Node records that name a geometry hold a reference (objects/mesh-binding.ts counts
//   them): its record slot is freed once nothing names it and it was disposed or collected. A disposed geometry still
//   named by a mesh keeps its slot; if it is drawn again, the engine finds its attributes missing at the expected
//   generation, asks main through the geometry request ring, and main rebinds and re-uploads it on the next render
//   (one frame later than three). Collected facades release through a FinalizationRegistry.
import { Attribute_Record, Geometry_Record, Index_Format, Vertex_Attribute, Vertex_Format, Vertex_View } from '../abi/abi.ts';
import { releaseList, writeList } from '../runtime/lists.ts';
import type { RecordStore } from '../runtime/records.ts';
import { align4, takeGeometryRequests, UploadWriter, type BytePiece } from '../runtime/uploads.ts';
import { warnOnce } from '../utils.ts';
import type { BufferAttribute } from './BufferAttribute.ts';
import type { BufferGeometry as AnyBufferGeometry } from './BufferGeometry.ts';

type BufferGeometry = AnyBufferGeometry<any, any>;
import type { InterleavedBuffer } from './InterleavedBuffer.ts';
import type { InterleavedBufferAttribute } from './InterleavedBufferAttribute.ts';

/** An object owning a typed array the GPU reads: a BufferAttribute or an InterleavedBuffer. */
type Source = BufferAttribute | InterleavedBuffer;

/** A source's slot in one store and what of it the GPU holds (null: nothing uploaded yet). */
interface SourceBinding {
  store: RecordStore;
  slot: number;
  generation: number;
  uploaded: { version: number; bytes: number } | null;
}

/**
 * Geometry binding states: `unwritten` = slot taken, record not written yet; `bound` = record and attributes are
 * maintained; `released` = dispose() freed its attributes (the next flush that reaches it binds them again).
 */
type GeometryState = 'unwritten' | 'bound' | 'released';

interface GeometryBinding {
  store: RecordStore;
  handle: number;
  state: GeometryState;
  /** List handles of the record's groups, in order. */
  groups: number[];
  /** The facade was garbage-collected (its slot waits for the last node record naming it). */
  collected: boolean;
  /** The slot went back to the pool. */
  freed: boolean;
}

/** Per store: what the next render must flush, slots waiting for their release entry, and facades by geometry slot. */
interface StoreQueues {
  geometries: Set<BufferGeometry>;
  sources: Set<Source>;
  releases: { slot: number; generation: number }[];
  facades: (WeakRef<BufferGeometry> | undefined)[];
  /** By handle - 1: the binding and how many node records name it. */
  byHandle: (GeometryBinding | undefined)[];
  refs: number[];
  /** Geometries in state `bound` (renderer.info.memory.geometries). */
  bound: number;
}

const sources = new WeakMap<object, SourceBinding>();
const geometries = new WeakMap<object, GeometryBinding>();
const queues = new WeakMap<RecordStore, StoreQueues>();

const queuesOf = (store: RecordStore): StoreQueues => {
  let q = queues.get(store);
  if (q === undefined) {
    q = { geometries: new Set(), sources: new Set(), releases: [], facades: [], byHandle: [], refs: [], bound: 0 };
    queues.set(store, q);
  }
  return q;
};

const ATTRIBUTE = Attribute_Record.fields;
const GEOMETRY = Geometry_Record.fields;
const VIEW = Vertex_View.fields;

/** Collected sources: queue the release of their slot (the GPU buffer goes with the next commit). */
const sourceRegistry = new FinalizationRegistry<{ store: RecordStore; slot: number; generation: number }>(({ store, slot, generation }) => {
  if (!store.disposed) queuesOf(store).releases.push({ slot, generation });
});

/** Empties a geometry's record so nothing draws it, and returns its slot to the pool (the facade, if alive, detaches). */
const freeGeometry = (q: StoreQueues, b: GeometryBinding): void => {
  const { store, handle } = b;
  b.freed = true;
  const word = store.address('geometry', handle, 0) / 4;
  store.u32[word + (GEOMETRY.attributes.offset + Vertex_Attribute.Position * Vertex_View.stride) / 4 + VIEW.attribute.index] = 0;
  store.u32[word + GEOMETRY.index.index] = 0;
  store.u32[word + GEOMETRY.groups.index] = 0;
  store.u32[word + GEOMETRY.group_list.index] = 0;
  store.markDirty('geometry', handle);
  releaseList(store, b.groups);
  const facade = q.facades[handle - 1]?.deref();
  if (facade !== undefined) {
    geometries.delete(facade);
    q.geometries.delete(facade);
  }
  geometryRegistry.unregister(b);
  q.facades[handle - 1] = undefined;
  q.byHandle[handle - 1] = undefined;
  if (b.state === 'bound') q.bound--;
  store.allocators.geometry.release(handle - 1);
};

/** Frees `b` if nothing names it and its geometry was disposed (state `released`) or collected. */
const maybeFreeGeometry = (q: StoreQueues, b: GeometryBinding): void => {
  if (b.freed || b.store.disposed || q.refs[b.handle - 1] !== 0) return;
  if (b.collected || b.state === 'released') freeGeometry(q, b);
};

/** Collected geometries: freed now, or when the last node record naming them lets go. */
const geometryRegistry = new FinalizationRegistry<GeometryBinding>((b) => {
  b.collected = true;
  maybeFreeGeometry(queuesOf(b.store), b);
});

/** A node record now names geometry handle `handle` (0: none). */
export const retainGeometry = (store: RecordStore, handle: number): void => {
  if (handle === 0) return;
  const refs = queuesOf(store).refs;
  refs[handle - 1] = refs[handle - 1]! + 1;
};

/** A node record stopped naming geometry handle `handle` (0: none); frees it if that was the last reference. */
export const releaseGeometryRef = (store: RecordStore, handle: number): void => {
  if (handle === 0) return;
  const q = queuesOf(store);
  q.refs[handle - 1] = q.refs[handle - 1]! - 1;
  const b = q.byHandle[handle - 1];
  if (b !== undefined) maybeFreeGeometry(q, b);
};

/**
 * Storage behind the tracked accessors: symbol-keyed, non-enumerable own properties, so Object.keys,
 * getOwnPropertyNames, JSON, spread and structuredClone see exactly three's fields (only Reflect.ownKeys shows them),
 * and declared types stay structural (@types/three values remain assignable).
 */
const STORE = {
  count: Symbol('count'),
  version: Symbol('version'),
  index: Symbol('index'),
  attributes: Symbol('attributes'),
  groups: Symbol('groups'),
  start: Symbol('start'),
  owner: Symbol('owner'),
} as const;

type Stored = Record<symbol, any>;

/** Shared accessors (one function pair per key for every instance, so instances keep one fast V8 map). */
const SOURCE_ACCESSORS: Record<'count' | 'version', PropertyDescriptor & ThisType<Stored>> = {
  count: { enumerable: true, configurable: true, get() { return this[STORE.count]; }, set(v: number) { this[STORE.count] = v; sourceChanged(this as unknown as Source); } },
  version: { enumerable: true, configurable: true, get() { return this[STORE.version]; }, set(v: number) { this[STORE.version] = v; sourceChanged(this as unknown as Source); } },
};

const GEOMETRY_ACCESSORS: Record<'index' | 'attributes' | 'groups', PropertyDescriptor & ThisType<Stored>> = {
  index: { enumerable: true, configurable: true, get() { return this[STORE.index]; }, set(v: unknown) { this[STORE.index] = v; geometryChanged(this as unknown as BufferGeometry); } },
  attributes: { enumerable: true, configurable: true, get() { return this[STORE.attributes]; }, set(v: unknown) { this[STORE.attributes] = v; geometryChanged(this as unknown as BufferGeometry); } },
  groups: { enumerable: true, configurable: true, get() { return this[STORE.groups]; }, set(v: unknown) { this[STORE.groups] = v; geometryChanged(this as unknown as BufferGeometry); } },
};

/** drawRange fields report to the geometry held in STORE.owner. */
const DRAW_RANGE_ACCESSORS: PropertyDescriptorMap & ThisType<Stored> = {
  start: { enumerable: true, configurable: true, get() { return this[STORE.start]; }, set(v: number) { this[STORE.start] = v; geometryChanged(this[STORE.owner]); } },
  count: { enumerable: true, configurable: true, get() { return this[STORE.count]; }, set(v: number) { this[STORE.count] = v; geometryChanged(this[STORE.owner]); } },
};

/** Defines `key` (`count`, `version`) on a source as a tracked own accessor holding `value`; writes queue the source (sourceChanged). */
export const defineTracked = (source: Source, key: 'count' | 'version', value: number): void => {
  Object.defineProperty(source, STORE[key], { writable: true, value });
  Object.defineProperty(source, key, SOURCE_ACCESSORS[key]);
};

/** The same for a geometry field (`index`, `attributes`, `groups`); writes queue the geometry (geometryChanged). */
export const defineGeometryField = (geometry: BufferGeometry, key: 'index' | 'attributes' | 'groups', value: unknown): void => {
  Object.defineProperty(geometry, STORE[key], { writable: true, value });
  Object.defineProperty(geometry, key, GEOMETRY_ACCESSORS[key]);
};

/** A geometry's `drawRange`: a plain object `{ start: 0, count: Infinity }` whose field writes queue `geometry`. */
export const createDrawRange = (geometry: BufferGeometry): { start: number; count: number } => {
  const range = {} as Stored;
  Object.defineProperties(range, {
    [STORE.start]: { writable: true, value: 0 },
    [STORE.count]: { writable: true, value: Infinity },
    [STORE.owner]: { writable: true, value: geometry },
  });
  Object.defineProperties(range, DRAW_RANGE_ACCESSORS);
  return range as unknown as { start: number; count: number };
};

/** Called by the `count`/`version` setters of a source: queues it if a renderer holds it. */
export const sourceChanged = (source: Source): void => {
  const b = sources.get(source);
  if (b !== undefined) queuesOf(b.store).sources.add(source);
};

/** Called by geometry setters (index, attributes, groups, drawRange, ...): queues it if a renderer holds it. */
export const geometryChanged = (geometry: BufferGeometry): void => {
  const b = geometries.get(geometry);
  if (b !== undefined) queuesOf(b.store).geometries.add(geometry);
};

/**
 * Handle of `geometry`'s record in `store`, binding it on first use (its record is written by the next flush).
 * Called when a mesh's node record is written. Throws when the geometry belongs to another renderer.
 */
export const attachGeometry = (geometry: BufferGeometry, store: RecordStore): number => {
  const existing = geometries.get(geometry);
  if (existing !== undefined) {
    if (existing.store !== store) throw new Error('locus3d: geometry is already used by another renderer (not supported yet)');
    if (existing.state !== 'bound') queuesOf(store).geometries.add(geometry);
    return existing.handle;
  }
  const handle = store.allocate('geometry');
  const binding: GeometryBinding = { store, handle, state: 'unwritten', groups: [], collected: false, freed: false };
  geometries.set(geometry, binding);
  const q = queuesOf(store);
  q.facades[handle - 1] = new WeakRef(geometry);
  q.byHandle[handle - 1] = binding;
  q.refs[handle - 1] = 0;
  q.geometries.add(geometry);
  geometryRegistry.register(geometry, binding, binding);
  return handle;
};

/** Three's renderer listens for 'dispose' on rendered geometries and attributes; so do we (same listener semantics). */
function onGeometryDispose(this: BufferGeometry): void {
  const b = geometries.get(this);
  if (b === undefined || b.state !== 'bound') return;
  b.state = 'released';
  queuesOf(b.store).bound--;
  this.removeEventListener('dispose', onGeometryDispose as never);
  if (this.index !== null) releaseSource(this.index);
  for (const attribute of Object.values(this.attributes)) {
    const source = sourceOf(attribute as BufferAttribute | InterleavedBufferAttribute);
    if (source !== null) releaseSource(source);
  }
  maybeFreeGeometry(queuesOf(b.store), b);
}

function onAttributeDispose(this: BufferAttribute): void {
  releaseSource(this);
}

/** Unbinds a source; its slot and GPU buffer are released by the next commit. */
const releaseSource = (source: Source): void => {
  const b = sources.get(source);
  if (b === undefined) return;
  sources.delete(source);
  sourceRegistry.unregister(b);
  if ((source as BufferAttribute).isBufferAttribute === true) (source as BufferAttribute).removeEventListener('dispose', onAttributeDispose as never);
  const q = queuesOf(b.store);
  q.sources.delete(source);
  q.releases.push({ slot: b.slot, generation: b.generation });
};

/** The data source behind an attribute (null for GLBufferAttribute, which has no array). */
const sourceOf = (attribute: BufferAttribute | InterleavedBufferAttribute | undefined | null): Source | null => {
  if (attribute === undefined || attribute === null) return null;
  if ((attribute as InterleavedBufferAttribute).isInterleavedBufferAttribute === true) return (attribute as InterleavedBufferAttribute).data;
  if ((attribute as BufferAttribute).isBufferAttribute === true) return attribute as BufferAttribute;
  return null;
};

/** Vertex formats the engine draws, by array type and itemSize (others are not drawn yet, see COMPAT.md). */
const VERTEX_FORMATS: Readonly<Record<string, Readonly<Record<number, number>>>> = {
  Float32Array: { 1: Vertex_Format.Float32, 2: Vertex_Format.Float32x2, 3: Vertex_Format.Float32x3, 4: Vertex_Format.Float32x4 },
  'Uint8Array normalized': { 2: Vertex_Format.Unorm8x2, 4: Vertex_Format.Unorm8x4 },
  'Int8Array normalized': { 2: Vertex_Format.Snorm8x2, 4: Vertex_Format.Snorm8x4 },
  'Uint16Array normalized': { 2: Vertex_Format.Unorm16x2, 4: Vertex_Format.Unorm16x4 },
  'Int16Array normalized': { 2: Vertex_Format.Snorm16x2, 4: Vertex_Format.Snorm16x4 },
};

/** Geometry attribute names per engine vertex input (Vertex_Attribute order). */
const VERTEX_ATTRIBUTES: readonly (readonly [string, number])[] = [
  ['position', Vertex_Attribute.Position],
  ['normal', Vertex_Attribute.Normal],
  ['uv', Vertex_Attribute.Uv],
  ['color', Vertex_Attribute.Color],
];

/** Index formats the engine draws, by array type. */
const INDEX_FORMATS: Readonly<Record<string, number>> = {
  Uint16Array: Index_Format.Uint16,
  Uint32Array: Index_Format.Uint32,
};

/** Where an attribute's items sit in its source's GPU buffer. */
const vertexView = (name: string, attribute: BufferAttribute | InterleavedBufferAttribute) => {
  const array = attribute.array;
  const bytesPer = array.BYTES_PER_ELEMENT;
  const interleaved = (attribute as InterleavedBufferAttribute).isInterleavedBufferAttribute === true;
  const type = attribute.normalized ? `${array.constructor.name} normalized` : array.constructor.name;
  const format = VERTEX_FORMATS[type]?.[attribute.itemSize] ?? Vertex_Format.None;
  if (format === Vertex_Format.None) warnOnce(`locus3d: ${name} attributes of ${type} x ${attribute.itemSize} are not drawn yet`);
  return {
    format,
    offset: interleaved ? (attribute as InterleavedBufferAttribute).offset * bytesPer : 0,
    stride: (interleaved ? (attribute as InterleavedBufferAttribute).data.stride : attribute.itemSize) * bytesPer,
  };
};

/** Binds `source` to an attribute slot of `store` (its upload is queued). Null while the attribute pool is full. */
const bindSource = (source: Source, store: RecordStore): SourceBinding | null => {
  const existing = sources.get(source);
  if (existing !== undefined) {
    if (existing.store !== store) throw new Error('locus3d: attribute is already used by another renderer (not supported yet)');
    return existing;
  }
  const slot = store.allocateSlot('attribute');
  if (slot === null) return null;
  const word = store.address('attribute', slot + 1, 0) / 4;
  const generation = store.u32[word + ATTRIBUTE.generation.index] || 1;
  store.u32[word + ATTRIBUTE.generation.index] = generation;
  const b: SourceBinding = { store, slot, generation, uploaded: null };
  sources.set(source, b);
  sourceRegistry.register(source, { store, slot, generation }, b);
  if ((source as BufferAttribute).isBufferAttribute === true) (source as BufferAttribute).addEventListener('dispose', onAttributeDispose as never);
  queuesOf(store).sources.add(source);
  return b;
};

/**
 * Rewrites `geometry`'s record from its current index, vertex attributes, groups, draw range and bounding sphere,
 * binding the sources it uses. False while a source cannot get a slot yet (the geometry stays queued).
 */
const writeGeometry = (geometry: BufferGeometry, b: GeometryBinding): boolean => {
  const { store, handle } = b;
  const attributes = VERTEX_ATTRIBUTES.map(([name]) => geometry.attributes[name] as BufferAttribute | InterleavedBufferAttribute | undefined);
  const bindings = attributes.map((a) => { const source = sourceOf(a); return source === null ? null : bindSource(source, store); });
  const indexSource = geometry.index;
  const indexBinding = indexSource === null ? null : bindSource(indexSource, store);
  if (attributes.some((a, i) => sourceOf(a) !== null && bindings[i] === null) || (indexSource !== null && indexBinding === null)) return false;
  const word = store.address('geometry', handle, 0) / 4;
  const u32 = store.u32;
  const f64 = (offset: number) => (store.address('geometry', handle, offset)) / 8;
  u32[word + GEOMETRY.revision.index] = u32[word + GEOMETRY.revision.index]! + 1;
  for (const [i, [name, slot]] of VERTEX_ATTRIBUTES.entries()) {
    const binding = bindings[i]!;
    const view = binding === null ? null : vertexView(name, attributes[i]!);
    const at = word + (GEOMETRY.attributes.offset + slot * Vertex_View.stride) / 4;
    u32[at + VIEW.attribute.index] = binding === null ? 0 : binding.slot + 1;
    u32[at + VIEW.generation.index] = binding?.generation ?? 0;
    u32[at + VIEW.format.index] = view?.format ?? Vertex_Format.None;
    u32[at + VIEW.offset.index] = view?.offset ?? 0;
    u32[at + VIEW.stride.index] = view?.stride ?? 0;
    u32[at + VIEW.item_size.index] = attributes[i]?.itemSize ?? 0;
  }
  u32[word + GEOMETRY.index.index] = indexBinding === null ? 0 : indexBinding.slot + 1;
  u32[word + GEOMETRY.index_generation.index] = indexBinding?.generation ?? 0;
  u32[word + GEOMETRY.index_format.index] = indexSource === null ? Index_Format.None : INDEX_FORMATS[indexSource.array.constructor.name] ?? Index_Format.None;
  b.groups = writeList(store, b.groups, geometry.groups.map((g) => [g.start, g.count, g.materialIndex ?? 0] as const));
  u32[word + GEOMETRY.groups.index] = geometry.groups.length;
  u32[word + GEOMETRY.group_list.index] = b.groups[0] ?? 0;
  const real = new Float64Array(store.u8.buffer); // f64 fields are not transforms, so not the Real view
  real[f64(GEOMETRY.draw_start.offset)] = geometry.drawRange.start;
  real[f64(GEOMETRY.draw_count.offset)] = geometry.drawRange.count;
  // three computes the bounding sphere on first use by culling or sorting and never refreshes it itself.
  if (geometry.boundingSphere === null) geometry.computeBoundingSphere();
  const sphere = geometry.boundingSphere!;
  real.set([sphere.center.x, sphere.center.y, sphere.center.z, sphere.radius], f64(GEOMETRY.bounds.offset));
  store.markDirty('geometry', handle);
  if (b.state !== 'bound') {
    b.state = 'bound';
    queuesOf(store).bound++;
    geometry.addEventListener('dispose', onGeometryDispose as never);
  }
  return true;
};

/** The byte pieces of `source` to upload now: everything, or its update ranges widened to 4-byte bounds. */
const piecesOf = (source: Source, full: boolean): BytePiece[] => {
  const array = source.array;
  const size = align4(array.byteLength);
  if (full) return [[0, size]];
  const bytes = array.BYTES_PER_ELEMENT;
  return source.updateRanges.map((r): BytePiece => {
    const start = Math.max(0, Math.min(size, Math.floor(r.start * bytes) & ~3));
    return [start, Math.max(start, Math.min(size, align4((r.start + r.count) * bytes)))];
  }).filter(([start, end]) => end > start);
};

/** Uploads `source` if its version moved past what the GPU holds, and rewrites its record. False if deferred. */
const flushSource = (source: Source, b: SourceBinding, writer: UploadWriter): boolean => {
  const { store } = b;
  const array = source.array as ArrayBufferView | null;
  const uploaded = b.uploaded;
  if (array !== null && array !== undefined && (uploaded === null || uploaded.version < source.version)) {
    const full = uploaded === null || uploaded.bytes !== array.byteLength || source.updateRanges.length === 0;
    const deferred = writer.write(b.slot + 1, b.generation, Math.max(4, align4(array.byteLength)), array, piecesOf(source, full));
    if (deferred === 'too-large') {
      console.error(`locus3d: an attribute of ${array.byteLength} bytes exceeds the staging capacity and is not drawn`);
    } else if (deferred !== null) {
      return false;
    }
    b.uploaded = { version: source.version, bytes: array.byteLength };
    if (uploaded !== null && source.updateRanges.length > 0) source.clearUpdateRanges();
    source.onUploadCallback();
  }
  const word = store.address('attribute', b.slot + 1, 0) / 4;
  store.u32[word + ATTRIBUTE.generation.index] = b.generation;
  new Float64Array(store.u8.buffer)[store.address('attribute', b.slot + 1, ATTRIBUTE.count.offset) / 8] = source.count;
  store.markDirty('attribute', b.slot + 1);
  return true;
};

/**
 * Render step, after main took commit buffer `buffer` (at `bufferAddress`): turns the engine's geometry requests and
 * every queued release, geometry and source into this commit's records and uploads. What does not fit stays queued.
 */
export const flushGeometry = (store: RecordStore, buffer: number, bufferAddress: number): void => {
  const q = queues.get(store);
  const requested = takeGeometryRequests(store);
  if (q === undefined) return;
  for (const handle of requested) {
    const geometry = q.facades[handle - 1]?.deref();
    if (geometry !== undefined) q.geometries.add(geometry);
  }
  if (q.releases.length === 0 && q.geometries.size === 0 && q.sources.size === 0) return;
  store.refreshViews();
  const writer = new UploadWriter(store, buffer, bufferAddress);
  let released = 0;
  for (const { slot, generation } of q.releases) {
    if (!writer.release(slot + 1, generation)) break;
    const word = store.address('attribute', slot + 1, 0) / 4;
    store.u32[word + ATTRIBUTE.generation.index] = generation + 1; // stale geometry references now mismatch
    store.markDirty('attribute', slot + 1);
    store.allocators.attribute.release(slot);
    released++;
  }
  q.releases.splice(0, released);
  for (const geometry of q.geometries) {
    if (writeGeometry(geometry, geometries.get(geometry)!)) q.geometries.delete(geometry);
  }
  for (const source of q.sources) {
    const b = sources.get(source);
    if (b === undefined || flushSource(source, b, writer)) q.sources.delete(source);
  }
};

/** Test probes: the engine binding of a source / geometry, if any. */
export const sourceBinding = (source: Source): Readonly<SourceBinding> | undefined => sources.get(source);
export const geometryBinding = (geometry: BufferGeometry): Readonly<GeometryBinding> | undefined => geometries.get(geometry);
/** renderer.info.memory.geometries: geometries of `store` that are bound and not disposed. */
export const boundGeometryCount = (store: RecordStore): number => queues.get(store)?.bound ?? 0;

/** Test probe: geometry records in use (bound to a slot) and the geometry pool's high-water mark. */
export const geometryCounts = (store: RecordStore) => ({
  records: queues.get(store)?.byHandle.filter((b) => b !== undefined).length ?? 0,
  highWater: store.allocators.geometry.highWater,
});

/** Test probe: queued work per store. */
export const pendingCounts = (store: RecordStore) => {
  const q = queues.get(store);
  return { geometries: q?.geometries.size ?? 0, sources: q?.sources.size ?? 0, releases: q?.releases.length ?? 0 };
};
