// A facade's link to engine memory: detached (own JS storage) until a renderer attaches it, then bound to one record for life.
import type { RecordStore } from './records.ts';

export type Binding = { state: 'detached' } | { state: 'attached'; store: RecordStore; handle: number };

export const DETACHED: Binding = { state: 'detached' };

/**
 * Handle of an already-attached facade, or null if it is detached. Throws when it belongs to another engine:
 * sharing facades between renderers needs one memory per page, which is not built yet.
 */
export const attachedHandle = (binding: Binding, store: RecordStore, what: string): number | null => {
  if (binding.state === 'detached') return null;
  if (binding.store !== store) throw new Error(`locus3d: ${what} is already used by another renderer (not supported yet)`);
  return binding.handle;
};
