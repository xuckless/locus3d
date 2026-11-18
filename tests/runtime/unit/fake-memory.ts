// Engine-shaped memory without the wasm engine, for unit tests: the generated layouts at made-up static addresses and a
// JS stand-in for the engine's pool growth (scene.grow: zeroed 64-aligned chunks, address before count).
import {
  Attribute_Chunk, Channel, Geometry_Chunk, Geometry_Requests, List_Chunk, Material_Chunk, Matrix_List_Chunk, Object_Chunk, Pool_Kind, Pool_Table, Pools, Query_Out,
  Staging_Chunk, Upload_List_Chunk,
} from '../../../js/src/abi/abi.ts';
import type { Addresses } from '../../../js/src/runtime/addresses.ts';
import type { EngineMemory } from '../../../js/src/runtime/memory.ts';
import { RecordStore } from '../../../js/src/runtime/records.ts';

const align = (n: number) => Math.ceil(n / 64) * 64;

const pools = 1024;
const channel = align(pools + Pools.size);
const requests = align(channel + Channel.size);
const heap = align(requests + Geometry_Requests.size);

/** Static regions laid out back to back; query regions are unused by the unit tests. */
export const FAKE_ADDRESSES: Addresses = {
  query_stack_top: 0,
  query_tls_base: 0,
  query_out: 512,
  engine_init_count: 512 + Query_Out.size,
  pools,
  channel,
  requests,
};

const CHUNK_BYTES: Record<number, number> = {
  [Pool_Kind.Object]: Object_Chunk.size,
  [Pool_Kind.Material]: Material_Chunk.size,
  [Pool_Kind.Geometry]: Geometry_Chunk.size,
  [Pool_Kind.Matrix_List_0]: Matrix_List_Chunk.size,
  [Pool_Kind.Matrix_List_1]: Matrix_List_Chunk.size,
  [Pool_Kind.Attribute]: Attribute_Chunk.size,
  [Pool_Kind.Staging_0]: Staging_Chunk.size,
  [Pool_Kind.Staging_1]: Staging_Chunk.size,
  [Pool_Kind.Upload_List_0]: Upload_List_Chunk.size,
  [Pool_Kind.Upload_List_1]: Upload_List_Chunk.size,
  [Pool_Kind.List]: List_Chunk.size,
};

/** A growable fake engine memory and its pool growth (what the engine instance's pools_grow does). */
export const fakeEngine = (maxBytes = 64 << 20) => {
  // Resizable (ES2024): views made without a length track growth, as engine views over a resizable memory buffer do.
  type Resizable = ArrayBuffer & { resize(bytes: number): void };
  const buffer = new (ArrayBuffer as unknown as new (bytes: number, options: { maxByteLength: number }) => Resizable)(heap, { maxByteLength: maxBytes });
  const mem: EngineMemory = { memory: null as never, buffer, shared: false, current: () => buffer };
  let top = heap;
  const i32 = new Int32Array(buffer);
  const word = (pool: number, field: { offset: number }, index = 0) => (pools + Pools.fields.tables.offset + pool * Pool_Table.stride + field.offset) / 4 + index;
  /** Grows every pool to max(wanted, minimum); `limit` caps the object pool (to test running out). */
  const grow = (minimum = 1, limit = Infinity) => {
    for (const pool of Object.values(Pool_Kind)) {
      const wanted = Math.max(Atomics.load(i32, word(pool, Pool_Table.fields.wanted)), minimum);
      const cap = pool === Pool_Kind.Object ? Math.min(wanted, limit) : wanted;
      for (let c = Atomics.load(i32, word(pool, Pool_Table.fields.chunk_count)); c < cap; c++) {
        const at = align(top);
        top = at + CHUNK_BYTES[pool]!;
        buffer.resize(top);
        Atomics.store(i32, word(pool, Pool_Table.fields.chunks, c), at);
        Atomics.store(i32, word(pool, Pool_Table.fields.chunk_count), c + 1);
      }
    }
  };
  grow();
  return { mem, grow };
};

/** A record store over a fresh fake engine whose pool requests grow synchronously (like main-single). */
export const fakeStore = (options: { sync?: boolean } = {}) => {
  const engine = fakeEngine();
  const store = new RecordStore(engine.mem, FAKE_ADDRESSES);
  if (options.sync !== false) store.onRequest = () => engine.grow();
  return { store, engine };
};
