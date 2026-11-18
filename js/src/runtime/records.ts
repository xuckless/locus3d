// Main-thread side of the pooled state: typed-array views over engine memory, per-chunk dirty state (dirty.ts), slot
// allocation, dirty sets, and copy-out of dirty record runs into a commit buffer. Layouts come from the generated js/src/abi/abi.ts
// through the KINDS table (record-kinds.ts).
import {
  CHUNK_SLOTS, Commit_Buffer, Matrix_Entry, MATRIX_LIST_CHUNK, Matrix_List_Chunk, Pool_Kind,
} from '../abi/abi.ts';
import type { Addresses } from './addresses.ts';
import { BLOCK_CELLS, DIRTY_BYTES, DIRTY_CELLS, DirtySet, GLOBAL_SET, ORPHAN_SET, touch } from './dirty.ts';
import type { EngineMemory } from './memory.ts';
import { PoolTables, SlotAllocator, spareChunks } from './pools.ts';
import { RealArray } from './real.ts';
import { idGroup, KIND_BY_INDEX, KINDS, recordId, type GroupSpec, type KindSpec, type RecordKind } from './record-kinds.ts';

/** Main-side companion of one published chunk. */
export interface ChunkCompanion {
  /** Byte address of the chunk. */
  base: number;
  /** Per (group, slot) cell: 1 = changed since last committed; then one flag per block of cells (dirty.ts layout). */
  dirty: Uint8Array;
  /** `dirty` as words, for skipping clean blocks four at a time. */
  dirtyWords: Uint32Array;
  /** Per cell: index of the dirty set that commits the record (default: the global set). */
  home: Uint16Array;
  /** Per cell: 1 = the next commit of the global set sends the record whatever its home (bind-time records). */
  withGlobal: Uint8Array;
  /** Per cell: the commit buffer holding the record's newest snapshot. */
  lastBuffer: Uint8Array;
}

/** Kinds addressed by handle (slot + 1) with a single group. */
export type PooledKind = 'material' | 'geometry' | 'attribute' | 'list';

const SLOT_SHIFT = Math.log2(CHUNK_SLOTS);
const ALL_DIRTY = 0x01010101;

/** Whether the block starting at cell `from` is dirty in every cell and has one home throughout. */
const wholeBlock = (dirtyWords: Uint32Array, home: Uint16Array, from: number): boolean => {
  const w0 = from >>> 2;
  for (let k = w0; k < w0 + BLOCK_CELLS / 4; k++) if (dirtyWords[k] !== ALL_DIRTY) return false;
  const h = home[from];
  for (let cell = from + 1; cell < from + BLOCK_CELLS; cell++) if (home[cell] !== h) return false;
  return true;
};

/**
 * Owns every main-side write to engine memory. Facades bind views at a record's live address and touch the record's
 * dirty cell on every write; commit copies the dirty records of the committed sets out (cost: flagged blocks).
 */
export class RecordStore {
  readonly addresses: Addresses;
  readonly tables: PoolTables;
  readonly allocators: Readonly<Record<RecordKind, SlotAllocator>>;
  /** Dirty sets by index; GLOBAL_SET and ORPHAN_SET always exist. */
  readonly sets: DirtySet[] = [];
  /** Called when a pool request grew (the runtime wakes or runs the engine instance). */
  onRequest: () => void = () => {};
  /** Set when the runtime is disposed: releases of collected objects are dropped. */
  disposed = false;
  u8!: Uint8Array;
  u32!: Uint32Array;
  i32!: Int32Array;
  f32!: Float32Array;
  /** View for Real (transform) fields: index = byte address / Real.bytes. */
  real!: RealArray;
  readonly #mem: EngineMemory;
  readonly #companions: ChunkCompanion[][] = KIND_BY_INDEX.map(() => []);
  /** By set index: 1 while copyDirtyInto commits that set. */
  #committing = new Uint8Array(4);

  constructor(mem: EngineMemory, addresses: Addresses) {
    this.#mem = mem;
    this.addresses = addresses;
    this.#bindViews(mem.buffer);
    this.tables = new PoolTables(this.i32, addresses.pools);
    const allocator = (kind: RecordKind) => new SlotAllocator(this.tables, KINDS[kind].pool, () => this.onRequest());
    this.allocators = { object: allocator('object'), material: allocator('material'), geometry: allocator('geometry'), attribute: allocator('attribute'), list: allocator('list') };
    this.sets[GLOBAL_SET] = new DirtySet(GLOBAL_SET);
    this.sets[ORPHAN_SET] = new DirtySet(ORPHAN_SET);
  }

  #bindViews(buffer: ArrayBufferLike): void {
    this.u8 = new Uint8Array(buffer);
    this.u32 = new Uint32Array(buffer);
    this.i32 = new Int32Array(buffer);
    this.f32 = new Float32Array(buffer);
    this.real = new RealArray(buffer);
  }

  get globalSet(): DirtySet {
    return this.sets[GLOBAL_SET]!;
  }

  get orphanSet(): DirtySet {
    return this.sets[ORPHAN_SET]!;
  }

  /** A new dirty set for a rendered root. */
  createSet(): DirtySet {
    const set = new DirtySet(this.sets.length);
    if (set.index > 0xffff) throw new Error('locus3d: too many rendered roots');
    this.sets.push(set);
    if (this.#committing.length < this.sets.length) this.#committing = new Uint8Array(this.#committing.length * 2);
    return set;
  }

  /** Companion of a published chunk (views are re-created first if the chunk lies beyond them). */
  companion(kind: RecordKind, chunk: number): ChunkCompanion {
    const list = this.#companions[KINDS[kind].index]!;
    let c = list[chunk];
    if (c === undefined) {
      const base = this.tables.chunkAddress(KINDS[kind].pool, chunk);
      if (base === 0) throw new Error(`locus3d: ${kind} chunk ${chunk} is not published`);
      if (this.u8.length < base + KINDS[kind].dirty + 2 * KINDS[kind].dirtyStride) this.#bindViews(this.#mem.current());
      const dirty = new Uint8Array(DIRTY_BYTES);
      const home = new Uint16Array(DIRTY_CELLS).fill(GLOBAL_SET);
      c = { base, dirty, dirtyWords: new Uint32Array(dirty.buffer), home, withGlobal: new Uint8Array(DIRTY_CELLS), lastBuffer: new Uint8Array(DIRTY_CELLS) };
      list[chunk] = c;
    }
    return c;
  }

  /** A slot of `kind` (its chunk published), or null until the engine grows the pool. */
  allocateSlot(kind: RecordKind): number | null {
    return this.allocators[kind].allocate();
  }

  /**
   * Handle (slot + 1) of a new material or geometry record. These pools stay a chunk ahead of use, so running out
   * means thousands were created within one engine wake; that throws (Phase 1 limitation, see COMPAT.md).
   */
  allocate(kind: PooledKind): number {
    const slot = this.allocateSlot(kind);
    if (slot === null) throw new Error(`locus3d: ${kind} pool exhausted until the engine grows it; render again next frame`);
    return slot + 1;
  }

  /** Byte address of byte `offset` of the (single-group) live record of material/geometry handle `handle`. */
  address(kind: PooledKind, handle: number, offset: number): number {
    return this.liveAddress(kind, handle - 1, 0) + offset;
  }

  /** Marks the (single-group) record of material/geometry handle `handle` for the next commit. */
  markDirty(kind: PooledKind, handle: number): void {
    this.mark(kind, handle - 1, 0);
  }

  /** Re-creates the typed-array views if memory grew beyond them (no-op for resizable buffers). */
  refreshViews(): void {
    const current = this.#mem.current();
    if (this.u8.buffer !== current || this.u8.length !== current.byteLength) this.#bindViews(current);
  }

  /** Byte address in the live copy of group `group` of global slot `slot`. */
  liveAddress(kind: RecordKind, slot: number, group: number): number {
    const spec = KINDS[kind];
    const g = spec.groups[group]!;
    return this.companion(kind, slot >>> SLOT_SHIFT).base + spec.live + g.offset + (slot & (CHUNK_SLOTS - 1)) * g.stride;
  }

  /** Byte address of the newest snapshot of a record (only meaningful once it has been committed). */
  snapshotAddress(kind: RecordKind, slot: number, group: number): number {
    const spec = KINDS[kind];
    const g = spec.groups[group]!;
    const c = this.companion(kind, slot >>> SLOT_SHIFT);
    const s = slot & (CHUNK_SLOTS - 1);
    return c.base + spec.snap + c.lastBuffer[group * CHUNK_SLOTS + s]! * spec.snapStride + g.offset + s * g.stride;
  }

  /** Cell of a record inside its companion's tags/lastBuffer. */
  cell(slot: number, group: number): number {
    return group * CHUNK_SLOTS + (slot & (CHUNK_SLOTS - 1));
  }

  /** Marks a record changed: the next commit of its home set copies it. */
  mark(kind: RecordKind, slot: number, group: number): void {
    touch(this.companion(kind, slot >>> SLOT_SHIFT).dirty, this.cell(slot, group));
  }

  /** Marks a record changed for the next commit of the global set, whatever its home (records written at bind). */
  markGlobal(kind: RecordKind, slot: number, group: number): void {
    const c = this.companion(kind, slot >>> SLOT_SHIFT);
    const cell = this.cell(slot, group);
    touch(c.dirty, cell);
    c.withGlobal[cell] = 1;
  }

  /** Makes `set` the set that commits a record (a pending change moves with it). */
  setHome(set: DirtySet, kind: RecordKind, slot: number, group: number): void {
    this.companion(kind, slot >>> SLOT_SHIFT).home[this.cell(slot, group)] = set.index;
  }

  /** Whether a record changed since it was last committed. */
  isDirty(kind: RecordKind, slot: number, group: number): boolean {
    return this.companion(kind, slot >>> SLOT_SHIFT).dirty[this.cell(slot, group)] !== 0;
  }

  /** Forgets a record's pending change (its slot was released). */
  clearDirty(kind: RecordKind, slot: number, group: number): void {
    const c = this.companion(kind, slot >>> SLOT_SHIFT);
    const cell = this.cell(slot, group);
    c.dirty[cell] = 0;
    c.withGlobal[cell] = 0;
  }

  /**
   * Copies every dirty record whose home is one of `sets` (or flagged withGlobal, when `sets` has the global set) from
   * the live copy into snapshot `buffer` (which main must own, state Writing), sets its dirty bit, records which buffer
   * holds it and clears it. Only flagged blocks are scanned; records adjacent in a chunk are copied as one run.
   */
  copyDirtyInto(buffer: number, sets: readonly DirtySet[]): void {
    const committing = this.#committing;
    for (const set of sets) committing[set.index] = 1;
    const global = committing[GLOBAL_SET] === 1;
    for (const kind of KIND_BY_INDEX) {
      const spec = KINDS[kind];
      for (const c of this.#companions[spec.index]!) {
        if (c === undefined) continue;
        for (let g = 0; g < spec.groups.length; g++) this.#copyGroup(c, spec, g, buffer, committing, global);
      }
    }
    for (const set of sets) committing[set.index] = 0;
  }

  /** copyDirtyInto for group `g` of one chunk. */
  #copyGroup(c: ChunkCompanion, spec: KindSpec, g: number, buffer: number, committing: Uint8Array, global: boolean): void {
    const { dirty, dirtyWords, home, withGlobal, lastBuffer } = c;
    const group = spec.groups[g]!;
    const first = g * CHUNK_SLOTS;
    const blocksPerGroup = CHUNK_SLOTS / BLOCK_CELLS;
    const flags = DIRTY_CELLS + g * blocksPerGroup;
    let runStart = -1;
    let runEnd = -1;
    for (let w = flags >>> 2; w < (flags + blocksPerGroup) >>> 2; w++) {
      if (dirtyWords[w] === 0) continue; // four clean blocks
      for (let block = w << 2; block < (w + 1) << 2; block++) {
        if (dirty[block] === 0) continue;
        let left = 0;
        const from = first + (block - flags) * BLOCK_CELLS;
        if (committing[home[from]!] === 1 && wholeBlock(dirtyWords, home, from)) {
          // Every cell changed and has one committed home (the common animated case): clear the block word-wise.
          const w0 = from >>> 2;
          for (let k = w0; k < w0 + BLOCK_CELLS / 4; k++) dirtyWords[k] = 0;
          withGlobal.fill(0, from, from + BLOCK_CELLS);
          lastBuffer.fill(buffer, from, from + BLOCK_CELLS);
          const slot = from - first;
          if (slot !== runEnd) {
            if (runEnd > runStart) this.#copyRun(c, spec, group, buffer, runStart, runEnd);
            runStart = slot;
          }
          runEnd = slot + BLOCK_CELLS;
          dirty[block] = 0;
          continue;
        }
        for (let cell = from; cell < from + BLOCK_CELLS; cell++) {
          if (dirty[cell] === 0) continue;
          if (committing[home[cell]!] !== 1 && !(global && withGlobal[cell] === 1)) {
            left = 1;
            continue;
          }
          dirty[cell] = 0;
          withGlobal[cell] = 0;
          lastBuffer[cell] = buffer;
          const slot = cell - first;
          if (slot !== runEnd) {
            if (runEnd > runStart) this.#copyRun(c, spec, group, buffer, runStart, runEnd);
            runStart = slot;
          }
          runEnd = slot + 1;
        }
        dirty[block] = left;
      }
    }
    if (runEnd > runStart) this.#copyRun(c, spec, group, buffer, runStart, runEnd);
  }

  /** Copies slots [start, end) of one group from the live copy into snapshot `buffer` and sets their dirty bits. */
  #copyRun(c: ChunkCompanion, spec: KindSpec, g: GroupSpec, buffer: number, start: number, end: number): void {
    const { u8, u32 } = this;
    const base = c.base;
    const src = base + spec.live + g.offset + start * g.stride;
    const dst = base + spec.snap + buffer * spec.snapStride + g.offset + start * g.stride;
    u8.copyWithin(dst, src, src + (end - start) * g.stride);
    const bits = (base + spec.dirty + buffer * spec.dirtyStride + g.bits) / 4;
    for (let s = start; s < end; ) {
      const word = s >>> 5;
      const lo = s & 31;
      const hi = Math.min(32, lo + (end - s));
      u32[bits + word]! |= (hi === 32 ? 0xffffffff : (1 << hi) - 1) & ~((1 << lo) - 1);
      s += hi - lo;
    }
  }

  /**
   * Appends one matrix entry to commit buffer `buffer` (at byte address `bufferAddress`, owned by main). Returns false
   * (and asks the engine for more list chunks) when the buffer's list is full.
   */
  appendMatrix(buffer: number, bufferAddress: number, slot: number, generation: number, role: number, values: ArrayLike<number>): boolean {
    const pool = Pool_Kind.Matrix_List_0 + buffer;
    const countWord = (bufferAddress + Commit_Buffer.fields.matrix_count.offset) / 4;
    const index = this.u32[countWord]!;
    const chunk = Math.floor(index / MATRIX_LIST_CHUNK);
    if (chunk >= this.tables.chunkCount(pool)) {
      if (this.tables.want(pool, chunk + 1 + spareChunks(chunk + 1))) this.onRequest();
      return false;
    }
    const base = this.tables.chunkAddress(pool, chunk);
    if (this.u8.length < base + Matrix_List_Chunk.size) this.#bindViews(this.#mem.current());
    const at = base + Matrix_List_Chunk.fields.entries.offset + (index % MATRIX_LIST_CHUNK) * Matrix_Entry.stride;
    const f = Matrix_Entry.fields;
    this.u32[(at + f.slot.offset) / 4] = slot;
    this.u32[(at + f.generation.offset) / 4] = generation;
    this.u32[(at + f.role.offset) / 4] = role;
    const v = (at + f.value.offset) / 8;
    for (let k = 0; k < 16; k++) this.real[v + k] = values[k]!;
    this.u32[countWord] = index + 1;
    return true;
  }

  /** Whether `slot` of `kind` lies in a published chunk. */
  isPublished(kind: RecordKind, slot: number): boolean {
    return (slot >>> SLOT_SHIFT) < this.tables.chunkCount(KINDS[kind].pool);
  }

  /** Dense id of a record (exported for tests). */
  static id(kind: RecordKind, slot: number, group: number): number {
    return recordId(KINDS[kind].index, slot >>> SLOT_SHIFT, group, slot & (CHUNK_SLOTS - 1));
  }

  /** Group index of a dense id (exported for tests). */
  static group(id: number): number {
    return idGroup(id);
  }
}
