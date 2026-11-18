// Main side of the pools: reads the chunk tables the engine instance publishes, asks for more chunks ahead of use, and
// hands out slots (free list first, then the next never-used slot) inside published chunks. Never blocks: a pool with
// no free slot returns null and the caller keeps the facade detached until the engine has grown it.
import { CHUNK_SLOTS, MAX_POOL_CHUNKS, Pool_Table, Pools } from '../abi/abi.ts';

/** How many chunks to keep allocated ahead of the highest one in use (declared policy: half again, at least one). */
export const spareChunks = (used: number): number => Math.max(1, Math.ceil(used / 2));

/** Atomics view of the shared pool tables (base = abi_pools address). */
export class PoolTables {
  readonly #i32: Int32Array;
  readonly #base: number;

  constructor(i32: Int32Array, base: number) {
    this.#i32 = i32;
    this.#base = base;
  }

  #word(pool: number, field: { offset: number }, index = 0): number {
    return (this.#base + Pools.fields.tables.offset + pool * Pool_Table.stride + field.offset) / 4 + index;
  }

  /** Chunks whose address the engine has published (acquire). */
  chunkCount(pool: number): number {
    return Math.min(Atomics.load(this.#i32, this.#word(pool, Pool_Table.fields.chunk_count)), MAX_POOL_CHUNKS);
  }

  chunkAddress(pool: number, chunk: number): number {
    return Atomics.load(this.#i32, this.#word(pool, Pool_Table.fields.chunks, chunk)) >>> 0;
  }

  wanted(pool: number): number {
    return Atomics.load(this.#i32, this.#word(pool, Pool_Table.fields.wanted));
  }

  /** Raises the pool's request to `chunks` (never lowers it). Returns true if the request grew. */
  want(pool: number, chunks: number): boolean {
    const target = Math.min(chunks, MAX_POOL_CHUNKS);
    if (this.wanted(pool) >= target) return false;
    Atomics.store(this.#i32, this.#word(pool, Pool_Table.fields.wanted), target);
    return true;
  }

  /** Int32 index of the chunk_count word, for Atomics.waitAsync. */
  countWord(pool: number): number {
    return this.#word(pool, Pool_Table.fields.chunk_count);
  }
}

/** Slots of one pool: a free list of released slots and the next never-used slot. */
export class SlotAllocator {
  readonly #free: number[] = [];
  #next = 0;

  constructor(private readonly tables: PoolTables, private readonly pool: number, private readonly request: () => void) {}

  /** A global slot inside a published chunk, or null if the pool is full until the engine grows it. */
  allocate(): number | null {
    const reused = this.#free.pop();
    if (reused !== undefined) return reused;
    const slot = this.#next;
    const chunk = Math.floor(slot / CHUNK_SLOTS);
    if (chunk >= this.tables.chunkCount(this.pool)) {
      this.reserve(chunk + 1); // main-single grows synchronously here
      if (chunk >= this.tables.chunkCount(this.pool)) return null;
    }
    this.#next = slot + 1;
    if (slot % CHUNK_SLOTS === 0) this.reserve(chunk + 1);
    return slot;
  }

  release(slot: number): void {
    this.#free.push(slot);
  }

  /** Highest slot ever handed out + 1. */
  get highWater(): number {
    return this.#next;
  }

  /** Asks for chunks so that `usedChunks` plus the spare are allocated; wakes the engine if the request grew. */
  reserve(usedChunks: number): void {
    if (this.tables.want(this.pool, usedChunks + spareChunks(usedChunks))) this.request();
  }
}
