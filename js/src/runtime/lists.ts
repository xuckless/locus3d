// Linked lists in the List pool (geometry groups, mesh material arrays): written by main into live records, read by the
// engine's render list (core/drawlist). Each list keeps its slots across rewrites; entries are linked by `next`.
import { List_Entry } from '../abi/abi.ts';
import type { RecordStore } from './records.ts';

const ENTRY = List_Entry.fields;

/** One entry: start, count, value (group: start, count, materialIndex; material array: 0, 0, material handle). */
export type ListValue = readonly [start: number, count: number, value: number];

/**
 * Writes `values` as a list, reusing the slots of `previous` (handles, in order) and taking or releasing slots for the
 * difference. Returns the handles now used; the first is the list head (none for an empty list).
 */
export const writeList = (store: RecordStore, previous: readonly number[], values: readonly ListValue[]): number[] => {
  const handles = previous.slice(0, values.length);
  while (handles.length < values.length) handles.push(store.allocate('list'));
  releaseList(store, previous.slice(values.length));
  const real = new Float64Array(store.u8.buffer);
  for (let i = 0; i < values.length; i++) {
    const [start, count, value] = values[i]!;
    const h = handles[i]!;
    real[store.address('list', h, ENTRY.start.offset) / 8] = start;
    real[store.address('list', h, ENTRY.count.offset) / 8] = count;
    store.u32[store.address('list', h, ENTRY.value.offset) / 4] = value;
    store.u32[store.address('list', h, ENTRY.next.offset) / 4] = handles[i + 1] ?? 0;
    store.markDirty('list', h);
  }
  return handles;
};

/** Handles of the list starting at `head` (0: empty), following the live `next` links. */
export const readList = (store: RecordStore, head: number): number[] => {
  const handles: number[] = [];
  for (let h = head; h !== 0; h = store.u32[store.address('list', h, ENTRY.next.offset) / 4]!) handles.push(h);
  return handles;
};

/** The `value` of list entry `handle` (a group's materialIndex, or a material handle). */
export const listValue = (store: RecordStore, handle: number): number => store.u32[store.address('list', handle, ENTRY.value.offset) / 4]!;

/** Frees the slots of a list nothing references any more. */
export const releaseList = (store: RecordStore, handles: readonly number[]): void => {
  for (const h of handles) store.allocators.list.release(h - 1);
};
