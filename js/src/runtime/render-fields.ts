// The render-list fields of an object's node record (id, layers, renderOrder, frustumCulled, isGroup), written with
// every node-record write (core/object-binding.ts writeNode). Mesh keeps them current between writes (objects/Mesh.ts).
import { Node_Flag, Object_Node } from '../abi/abi.ts';
import type { RecordStore } from './records.ts';

const NODE = Object_Node.fields;

/** f64 view of the store's memory, re-created only when the buffer changes. */
let f64: Float64Array<ArrayBufferLike> = new Float64Array(0);

/** The fields three's projectObject reads, structurally (any Object3D). */
interface RenderFieldsSource {
  id: number;
  layers: { mask: number };
  renderOrder: number;
  frustumCulled: boolean;
  isGroup?: boolean;
}

/** Writes the render-list fields of `o` into the live node record at byte address `at` (flags already written). */
export const writeRenderFields = (o: RenderFieldsSource, store: RecordStore, at: number): void => {
  const w = at / 4;
  store.u32[w + NODE.id.index] = o.id;
  store.u32[w + NODE.layers.index] = o.layers.mask;
  if (f64.buffer !== store.u8.buffer) f64 = new Float64Array(store.u8.buffer);
  f64[(at + NODE.render_order.offset) / 8] = o.renderOrder;
  store.u32[w + NODE.flags.index]! |= (o.frustumCulled ? Node_Flag.Frustum_Culled : 0) | (o.isGroup === true ? Node_Flag.Group : 0);
};
