// Render fields a drawn class tracks (Mesh: geometry, material, renderOrder, frustumCulled, layers, layers.mask): own
// enumerable accessors at three's key positions whose setters rewrite the node record, so changes reach the engine
// without a per-frame walk. Getters and setters are shared by every instance and the values live in NodeState
// (Layers: two non-enumerable fields), so all instances of a class keep one fast V8 map.
import { Layers } from './Layers.ts';
import { writeNode } from './object-binding.ts';
import type { Object3D } from './Object3D.ts';
import type { NodeState } from './object-state.ts';

/** Set (true) on the prototype of a class whose instances track their render fields; read once per construction. */
export const RENDER_TRACKED: unique symbol = Symbol('locus3d.renderTracked');

/** Whether `o`'s class tracks its render fields. */
export const tracksRenderFields = (o: object): boolean => (o as { [RENDER_TRACKED]?: boolean })[RENDER_TRACKED] === true;

type Tracked = Object3D & { _n: NodeState };

/** A Layers whose `mask` is an accessor; `_m` holds the mask, `_o` the object whose node record it feeds. */
interface TrackedLayers extends Layers {
  _m: number;
  _o: Object3D;
}

const MASK: PropertyDescriptor & ThisType<TrackedLayers> = {
  enumerable: true, configurable: true,
  get() { return this._m; },
  set(v: number) { this._m = v; writeNode(this._o); },
};

/** A new tracked Layers (three's default mask) for `owner`; built with Object.create so its map is shared. */
export const createTrackedLayers = (owner: Object3D): Layers => {
  const l = Object.create(Layers.prototype) as TrackedLayers;
  Object.defineProperty(l, 'mask', MASK);
  Object.defineProperties(l, { _m: { writable: true, value: 1 | 0 }, _o: { writable: true, value: owner } });
  return l;
};

/**
 * Points `layers.mask` writes at `owner`. A Layers built by createTrackedLayers just changes owner (the last object it
 * was assigned to, as three has no back link); a plain one is converted in place, which leaves that one Layers object
 * in V8 dictionary mode (assigning a foreign Layers to a mesh is rare).
 */
const adoptLayers = (layers: Layers, owner: Object3D): void => {
  if (Object.prototype.hasOwnProperty.call(layers, '_o')) {
    (layers as TrackedLayers)._o = owner;
    return;
  }
  const mask = layers.mask;
  Object.defineProperty(layers, 'mask', MASK);
  Object.defineProperties(layers, { _m: { writable: true, value: mask }, _o: { writable: true, value: owner } });
};

/** Shared accessors of the tracked fields, by key. Defined by Object3D's and Mesh's constructors in three's key order. */
export const TRACKED_ACCESSORS = {
  geometry: {
    enumerable: true, configurable: true,
    get() { return this._n.geometry; },
    set(v: unknown) { this._n.geometry = v; writeNode(this); },
  },
  material: {
    enumerable: true, configurable: true,
    get() { return this._n.material; },
    set(v: unknown) { this._n.material = v; writeNode(this); },
  },
  renderOrder: {
    enumerable: true, configurable: true,
    get() { return this._n.renderOrder; },
    set(v: number) { this._n.renderOrder = v; writeNode(this); },
  },
  frustumCulled: {
    enumerable: true, configurable: true,
    get() { return this._n.frustumCulled; },
    set(v: boolean) { this._n.frustumCulled = v; writeNode(this); },
  },
  layers: {
    enumerable: true, configurable: true,
    get() { return this._n.layers; },
    set(v: Layers) {
      if (typeof v === 'object' && v !== null) adoptLayers(v, this);
      this._n.layers = v;
      writeNode(this);
    },
  },
} as const satisfies Record<string, PropertyDescriptor & ThisType<Tracked>>;
