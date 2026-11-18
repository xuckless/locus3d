// Object.onBeforeRender / onAfterRender on main, around the commit. Only objects that set a callback are registered
// (objects/Mesh.ts), so a render costs nothing per object otherwise. For each registered object in the rendered scene
// that three's projectObject would push (visible chain, layers, frustum, visible material), onBeforeRender runs before
// the commit and onAfterRender after it, once per render item (per geometry group for material arrays), with three's
// arguments. Call order is registration order, not three's sorted draw order (deviation, see COMPAT.md).
import type { BufferGeometry } from '../core/BufferGeometry.ts';
import type { Object3D } from '../core/Object3D.ts';
import type { Material } from '../materials/Material.ts';
import type { Frustum } from '../math/Frustum.ts';

/** What a registered object needs to be (a Mesh, structurally). */
interface RenderableLike extends Object3D {
  geometry: BufferGeometry;
  material: Material | Material[];
  frustumCulled: boolean;
  intersectsFrustum(frustum: Frustum): boolean;
}

/** One callback invocation: the item three would render. */
interface Invocation {
  object: RenderableLike;
  material: Material;
  group: { start: number; count: number; materialIndex?: number } | null;
}

const registered = new Set<WeakRef<RenderableLike>>();
const known = new WeakSet<object>();

/** Registers an object whose onBeforeRender or onAfterRender is not Object3D's no-op. */
export const registerRenderCallbacks = (o: object): void => {
  if (known.has(o)) return;
  known.add(o);
  registered.add(new WeakRef(o as RenderableLike));
};

/** Whether `o` is under `scene` with every node on the way visible (projectObject prunes invisible subtrees). */
const reachable = (o: Object3D, scene: Object3D): boolean => {
  for (let x: Object3D | null = o; x !== null; x = x.parent) {
    if (!x.visible) return false;
    if (x === scene) return true;
  }
  return false;
};

/**
 * The render items of the registered objects three would push this render (frustum: the renderer's culling frustum),
 * with the material three hands the callbacks: scene.overrideMaterial for items whose material allows it.
 */
export const collectInvocations = (scene: Object3D, camera: Object3D, frustum: Frustum): Invocation[] => {
  const out: Invocation[] = [];
  const sceneLike = scene as unknown as { isScene?: boolean; overrideMaterial?: Material | null };
  const override = sceneLike.isScene === true ? sceneLike.overrideMaterial ?? null : null;
  const drawn = (m: Material): Material => (override !== null && m.allowOverride === true ? override : m);
  for (const ref of registered) {
    const o = ref.deref();
    if (o === undefined) { registered.delete(ref); continue; }
    if (!reachable(o, scene) || !o.layers.test(camera.layers)) continue;
    if (o.frustumCulled && !o.intersectsFrustum(frustum)) continue;
    const material = o.material;
    if (Array.isArray(material)) {
      for (const group of o.geometry.groups) {
        const m = material[group.materialIndex ?? 0];
        if (m !== undefined && m !== null && m.visible) out.push({ object: o, material: drawn(m), group });
      }
    } else if (material.visible) {
      out.push({ object: o, material: drawn(material), group: null });
    }
  }
  return out;
};

export const runBeforeRender = (invocations: readonly Invocation[], renderer: unknown, scene: Object3D, camera: Object3D): void => {
  for (const { object, material, group } of invocations) object.onBeforeRender(renderer, scene, camera, object.geometry, material, group);
};

export const runAfterRender = (invocations: readonly Invocation[], renderer: unknown, scene: Object3D, camera: Object3D): void => {
  for (const { object, material, group } of invocations) object.onAfterRender(renderer, scene, camera, object.geometry, material, group);
};
