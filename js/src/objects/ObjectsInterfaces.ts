// Structural shapes of what the objects accept from out-of-scope systems (renderers, textures, cameras); no runtime imports.
import type { Object3DJSONObject } from '../core/Object3D.ts';
import type { Box3 } from '../math/Box3.ts';
import type { Sphere } from '../math/Sphere.ts';

/** Maps a morph target's name to its index in `morphTargetInfluences`. */
export type MorphTargetDictionary = { [ key: string ]: number };

/** What a mesh's JSON object adds to Object3D's: the uuid of its geometry. */
export interface MeshJSONObject extends Object3DJSONObject {
  geometry: string;
}

/** What BatchedMesh keeps per geometry (also the shape of `_geometryInfo` entries in toJSON). */
export interface BatchedGeometryInfo {
  vertexStart: number;
  vertexCount: number;
  reservedVertexCount: number;
  indexStart: number;
  indexCount: number;
  reservedIndexCount: number;
  start: number;
  count: number;
  boundingBox: Box3 | null;
  boundingSphere: Sphere | null;
  active: boolean;
}

/** What BatchedMesh keeps per instance. */
export interface BatchedInstanceInfo {
  visible: boolean;
  active: boolean;
  geometryIndex: number;
}

/** One entry of the sorted multi-draw list handed to BatchedMesh.customSort. */
export interface BatchedRenderItem {
  start: number;
  count: number;
  z: number;
  index: number;
}

/** What BatchedMesh reads from the renderer in onBeforeRender/onBeforeShadow (out of scope: a renderer). */
export interface BatchedRendererLike {
  isWebGPURenderer?: boolean;
}

/** What BatchedMesh reads from the material it is drawn (or shadowed) with. */
export interface BatchedDrawMaterialLike {
  wireframe?: boolean;
  transparent?: boolean;
}
