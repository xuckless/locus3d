// The attribute-data channel of one commit buffer: staged bytes (Staging_* chunks), the upload list the engine applies
// in order (Upload_List_* chunks), and the engine's geometry request ring. Main owns the staging and the list of a
// buffer while it owns the buffer (frame-protocol.ts); the engine zeroes `upload_count`/`staging_used` once applied, so
// a reopened Ready buffer keeps what it already carries and a fresh one starts empty.
import {
  Commit_Buffer, Geometry_Requests, GEOMETRY_REQUEST_CAPACITY, MAX_POOL_CHUNKS, Pool_Kind, Staging_Chunk, STAGING_CHUNK_BYTES,
  Upload_Entry, UPLOAD_LIST_CHUNK, Upload_List_Chunk, Upload_Op,
} from '../abi/abi.ts';
import type { RecordStore } from './records.ts';

/**
 * Bytes one commit buffer stages before further sources wait for the next commit. A source larger than this still
 * goes alone into an otherwise empty buffer, so staging memory (never returned to the system: wasm memory does not
 * shrink) stays at most max(budget, largest single source) per buffer instead of a whole frame's uploads.
 */
export const STAGING_BUDGET_BYTES = 32 << 20;

/** One contiguous byte range [start, end) of a source's array to upload; both multiples of 4. */
export type BytePiece = readonly [start: number, end: number];

/** Rounds a byte count up to the 4-byte multiple WebGPU's writeBuffer needs. */
export const align4 = (bytes: number): number => (bytes + 3) & ~3;

/** Why a write did not go into this commit. */
export type Deferral = 'staging' | 'list' | 'too-large';

/** Appends uploads to commit buffer `buffer` (main must own it, state Writing). */
export class UploadWriter {
  readonly #store: RecordStore;
  readonly #countWord: number;
  readonly #usedWord: number;
  readonly #staging: number;
  readonly #list: number;

  constructor(store: RecordStore, buffer: number, bufferAddress: number) {
    this.#store = store;
    this.#countWord = (bufferAddress + Commit_Buffer.fields.upload_count.offset) / 4;
    this.#usedWord = (bufferAddress + Commit_Buffer.fields.staging_used.offset) / 4;
    this.#staging = Pool_Kind.Staging_0 + buffer;
    this.#list = Pool_Kind.Upload_List_0 + buffer;
  }

  /** Staging bytes this buffer already carries. */
  get stagedBytes(): number {
    return this.#store.u32[this.#usedWord]!;
  }

  /** Queues the release of the GPU buffer of attribute `handle` at `generation`. False if the list must grow first. */
  release(handle: number, generation: number): boolean {
    const count = this.#store.u32[this.#countWord]!;
    if (!this.#ensure(this.#list, Math.floor(count / UPLOAD_LIST_CHUNK) + 1)) return false;
    this.#entry(count, Upload_Op.Release, handle, generation, 0, 0, 0, 0);
    this.#store.u32[this.#countWord] = count + 1;
    return true;
  }

  /**
   * Stages `pieces` of `array` for attribute `handle` (GPU buffer of `bufferSize` bytes at `generation`) and appends one
   * Write entry per piece and staging chunk. All or nothing: returns why it was deferred when it does not fit now.
   */
  write(handle: number, generation: number, bufferSize: number, array: ArrayBufferView, pieces: readonly BytePiece[]): Deferral | null {
    const store = this.#store;
    const used = store.u32[this.#usedWord]!;
    const count = store.u32[this.#countWord]!;
    let bytes = 0;
    let entries = 0;
    for (const [start, end] of pieces) {
      bytes += end - start;
      // Pieces are split where a staging chunk ends.
      for (let at = start, cursor = used + bytes - (end - start); at < end; ) {
        const n = Math.min(end - at, STAGING_CHUNK_BYTES - (cursor % STAGING_CHUNK_BYTES));
        at += n;
        cursor += n;
        entries++;
      }
    }
    if (used > 0 && used + bytes > STAGING_BUDGET_BYTES) return 'staging';
    const chunks = Math.ceil((used + bytes) / STAGING_CHUNK_BYTES);
    if (chunks > MAX_POOL_CHUNKS) return 'too-large';
    if (!this.#ensure(this.#staging, chunks)) return 'staging';
    if (!this.#ensure(this.#list, Math.ceil((count + entries) / UPLOAD_LIST_CHUNK))) return 'list';

    const src = new Uint8Array(array.buffer, array.byteOffset, array.byteLength);
    const u8 = store.u8;
    let cursor = used;
    let index = count;
    for (const [start, end] of pieces) {
      for (let at = start; at < end; ) {
        const within = cursor % STAGING_CHUNK_BYTES;
        const n = Math.min(end - at, STAGING_CHUNK_BYTES - within);
        const address = store.tables.chunkAddress(this.#staging, Math.floor(cursor / STAGING_CHUNK_BYTES)) + Staging_Chunk.fields.bytes.offset + within;
        const available = Math.max(0, Math.min(n, src.length - at));
        u8.set(src.subarray(at, at + available), address);
        if (available < n) u8.fill(0, address + available, address + n); // the 4-byte tail pad
        this.#entry(index++, Upload_Op.Write, handle, generation, bufferSize, at, address, n);
        at += n;
        cursor += n;
      }
    }
    store.u32[this.#usedWord] = cursor;
    store.u32[this.#countWord] = index;
    return null;
  }

  /** Makes sure `chunks` chunks of `pool` are published, asking the engine for them if not. */
  #ensure(pool: number, chunks: number): boolean {
    const tables = this.#store.tables;
    if (chunks <= tables.chunkCount(pool)) return true;
    if (chunks > MAX_POOL_CHUNKS) return false;
    if (tables.want(pool, chunks)) this.#store.onRequest(); // main-single grows synchronously here
    if (chunks > tables.chunkCount(pool)) return false;
    this.#store.refreshViews();
    return true;
  }

  #entry(index: number, op: number, handle: number, generation: number, bufferSize: number, dst: number, src: number, size: number): void {
    const store = this.#store;
    const at = store.tables.chunkAddress(this.#list, Math.floor(index / UPLOAD_LIST_CHUNK)) + Upload_List_Chunk.fields.entries.offset
      + (index % UPLOAD_LIST_CHUNK) * Upload_Entry.stride;
    const f = Upload_Entry.fields;
    const u32 = store.u32;
    u32[(at + f.op.offset) / 4] = op;
    u32[(at + f.attribute.offset) / 4] = handle;
    u32[(at + f.generation.offset) / 4] = generation;
    u32[(at + f.buffer_size.offset) / 4] = bufferSize;
    u32[(at + f.dst_offset.offset) / 4] = dst;
    u32[(at + f.src.offset) / 4] = src;
    u32[(at + f.size.offset) / 4] = size;
  }
}

/** Takes every geometry handle the engine has requested since the last call (consumer side of the ring). */
export const takeGeometryRequests = (store: RecordStore): number[] => {
  const base = store.addresses.requests;
  const i32 = store.i32;
  const headWord = (base + Geometry_Requests.fields.head.offset) / 4;
  const tailWord = (base + Geometry_Requests.fields.tail.offset) / 4;
  const head = Atomics.load(i32, headWord) >>> 0;
  const tail = Atomics.load(i32, tailWord) >>> 0;
  const handles: number[] = [];
  for (let n = tail; n !== head; n = (n + 1) >>> 0) {
    handles.push(store.u32[(base + Geometry_Requests.fields.handles.offset) / 4 + (n % GEOMETRY_REQUEST_CAPACITY)]!);
  }
  Atomics.store(i32, tailWord, head);
  return handles;
};
