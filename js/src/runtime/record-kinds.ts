// The pooled record kinds as data: where each group lives inside a chunk (generated layouts) and how a dirty-record id
// encodes (kind, chunk, group, slot). Commit, binding and the engine all read groups through this one table.
import {
  Attribute_Chunk, Attribute_Dirty, Attribute_Groups, Attribute_Record, CHUNK_SLOTS, Geometry_Chunk, Geometry_Dirty, Geometry_Groups, Geometry_Record, Material_Chunk, Material_Dirty, Material_Groups,
  Material_Record, MAX_POOL_CHUNKS, Object_Chunk, Object_Dirty, Object_Groups, Object_Node, Object_Position, Object_Quaternion,
  Object_Scale, Pool_Kind, List_Chunk, List_Dirty, List_Entry, List_Groups,
} from '../abi/abi.ts';

export type RecordKind = 'object' | 'material' | 'geometry' | 'attribute' | 'list';

export interface GroupSpec {
  /** Byte offset of the group's record array inside one copy (live/snap/render). */
  offset: number;
  /** Bytes per slot. */
  stride: number;
  /** Byte offset of the group's bitmap inside one buffer's dirty block. */
  bits: number;
}

export interface KindSpec {
  /** Dense index used in record ids. */
  index: number;
  pool: number;
  live: number;
  /** Offset of snapshot copy 0 and the distance to copy 1. */
  snap: number;
  snapStride: number;
  dirty: number;
  dirtyStride: number;
  groups: readonly GroupSpec[];
}

const group = (offset: number, stride: number, bits: number): GroupSpec => ({ offset, stride, bits });

export const KINDS: Readonly<Record<RecordKind, KindSpec>> = {
  object: {
    index: 0, pool: Pool_Kind.Object,
    live: Object_Chunk.fields.live.offset, snap: Object_Chunk.fields.snap.offset, snapStride: Object_Chunk.fields.snap.stride,
    dirty: Object_Chunk.fields.dirty.offset, dirtyStride: Object_Chunk.fields.dirty.stride,
    groups: [
      group(Object_Groups.fields.position.offset, Object_Position.stride, Object_Dirty.fields.position.offset),
      group(Object_Groups.fields.quaternion.offset, Object_Quaternion.stride, Object_Dirty.fields.quaternion.offset),
      group(Object_Groups.fields.scale.offset, Object_Scale.stride, Object_Dirty.fields.scale.offset),
      group(Object_Groups.fields.node.offset, Object_Node.stride, Object_Dirty.fields.node.offset),
    ],
  },
  material: {
    index: 1, pool: Pool_Kind.Material,
    live: Material_Chunk.fields.live.offset, snap: Material_Chunk.fields.snap.offset, snapStride: Material_Chunk.fields.snap.stride,
    dirty: Material_Chunk.fields.dirty.offset, dirtyStride: Material_Chunk.fields.dirty.stride,
    groups: [group(Material_Groups.fields.record.offset, Material_Record.stride, Material_Dirty.fields.record.offset)],
  },
  geometry: {
    index: 2, pool: Pool_Kind.Geometry,
    live: Geometry_Chunk.fields.live.offset, snap: Geometry_Chunk.fields.snap.offset, snapStride: Geometry_Chunk.fields.snap.stride,
    dirty: Geometry_Chunk.fields.dirty.offset, dirtyStride: Geometry_Chunk.fields.dirty.stride,
    groups: [group(Geometry_Groups.fields.record.offset, Geometry_Record.stride, Geometry_Dirty.fields.record.offset)],
  },
  attribute: {
    index: 3, pool: Pool_Kind.Attribute,
    live: Attribute_Chunk.fields.live.offset, snap: Attribute_Chunk.fields.snap.offset, snapStride: Attribute_Chunk.fields.snap.stride,
    dirty: Attribute_Chunk.fields.dirty.offset, dirtyStride: Attribute_Chunk.fields.dirty.stride,
    groups: [group(Attribute_Groups.fields.record.offset, Attribute_Record.stride, Attribute_Dirty.fields.record.offset)],
  },
  list: {
    index: 4, pool: Pool_Kind.List,
    live: List_Chunk.fields.live.offset, snap: List_Chunk.fields.snap.offset, snapStride: List_Chunk.fields.snap.stride,
    dirty: List_Chunk.fields.dirty.offset, dirtyStride: List_Chunk.fields.dirty.stride,
    groups: [group(List_Groups.fields.entry.offset, List_Entry.stride, List_Dirty.fields.entry.offset)],
  },
};

/** Object groups by name (indexes into KINDS.object.groups). */
export const OBJECT_GROUP = { position: 0, quaternion: 1, scale: 2, node: 3 } as const;

/** Kinds by dense index. */
export const KIND_BY_INDEX: readonly RecordKind[] = (Object.keys(KINDS) as RecordKind[]).sort((a, b) => KINDS[a].index - KINDS[b].index);

/** Groups reserved per kind in the id space (the most any kind has). */
export const MAX_GROUPS = 4;

const SLOT_BITS = Math.log2(CHUNK_SLOTS);
const GROUP_BITS = Math.log2(MAX_GROUPS);
const CHUNK_BITS = Math.log2(MAX_POOL_CHUNKS);

/** Dirty-record id of one group of one slot: kind | chunk | group | slot bit fields (fits 32 bits). */
export const recordId = (kind: number, chunk: number, groupIndex: number, slot: number): number =>
  (((kind << CHUNK_BITS | chunk) << GROUP_BITS | groupIndex) << SLOT_BITS | slot) >>> 0;

export const idKind = (id: number): number => id >>> (SLOT_BITS + GROUP_BITS + CHUNK_BITS);
export const idChunk = (id: number): number => (id >>> (SLOT_BITS + GROUP_BITS)) & (MAX_POOL_CHUNKS - 1);
export const idGroup = (id: number): number => (id >>> SLOT_BITS) & (MAX_GROUPS - 1);
export const idSlot = (id: number): number => id & (CHUNK_SLOTS - 1);
/** Index of (group, slot) inside a chunk's per-record arrays (dirty, home, lastBuffer). */
export const idCell = (id: number): number => id & ((MAX_GROUPS << SLOT_BITS) - 1);
