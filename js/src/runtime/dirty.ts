// Dirty state: which records changed since they were last committed, and which dirty set commits them.
//
// Every change stores 1 into the record's cell of its chunk's `dirty` bytes and 1 into the flag of the cell's block of
// BLOCK_CELLS cells (`touch`): two unconditional stores, no read and no list, so a facade write stays a few stores. A
// commit scans only flagged blocks (records.ts copyDirtyInto) and copies the cells whose dirty set it commits; it never
// walks objects.
//
// Sets exist per committed scope: the global set (node records, materials, geometries, slot releases: committed by
// every render), one set per rendered root (its tree's transform groups: committed when that root is rendered) and the
// orphan set (transform groups of bound objects outside every rendered root: committed once they rejoin one). Each cell
// has a home set (`home`, kept by binding); bind-time records are also flagged `withGlobal` so the next global commit
// sends them. Committing a root's transforms only with that root keeps each record's newest snapshot equal to its value
// at the root's last render, which deferred world matrices read (js/src/core/world-matrix.ts).
import { CHUNK_SLOTS } from '../abi/abi.ts';
import { MAX_GROUPS } from './record-kinds.ts';

/** Set index 0 is never used; these two always exist. */
export const GLOBAL_SET = 1;
export const ORPHAN_SET = 2;

/** Cells per chunk ((group, slot) pairs) and cells per block flag. */
export const DIRTY_CELLS = MAX_GROUPS * CHUNK_SLOTS;
export const BLOCK_SHIFT = 6;
export const BLOCK_CELLS = 1 << BLOCK_SHIFT;
/** Bytes of a chunk's dirty array: one per cell, then one flag per block (a multiple of 4, read as words by commits). */
export const DIRTY_BYTES = DIRTY_CELLS + DIRTY_CELLS / BLOCK_CELLS;

/** Records that cell `cell` of a chunk changed (the whole write-side cost of dirty tracking). */
export const touch = (dirty: Uint8Array, cell: number): void => {
  dirty[cell] = 1;
  dirty[DIRTY_CELLS + (cell >>> BLOCK_SHIFT)] = 1;
};

/** A committed scope: its index (what `home` cells hold) and the per-root state the commit of that scope needs. */
export class DirtySet {
  /** Facades of this scope whose matrices main may have changed since the scope's last commit (world-matrix.ts). */
  readonly exposed = new Set<object>();
  /** Subtrees added to this (rendered) root that still hold unbound objects; bound by its next render. */
  pendingBind: object[] = [];

  constructor(readonly index: number) {}
}
