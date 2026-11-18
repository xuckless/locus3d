// Differential tests for the classes built on Mesh (InstancedMesh, SkinnedMesh, BatchedMesh) vs three@0.187.0: every prototype
// member and property, with random geometries, instances, skeletons, rays and transforms.
import { describe, expect, it } from 'vitest';
import { KINDS, REAL, Rng, build, differential, ownKeys, surface } from './diff-harness.ts';
import './camera-light-fixtures.ts';
import './object-fixtures.ts';
import { OBJECT3D_DESCRIPTOR_DEVIATIONS, RAYCASTABLE_BASE_METHODS } from './object3d-methods.ts';

/** Mesh's engine-bound own accessors (see the header of js/src/objects/Mesh.ts) on top of Object3D's. */
const MESH_DESCRIPTOR_DEVIATIONS = [...OBJECT3D_DESCRIPTOR_DEVIATIONS, 'geometry', 'material', 'renderOrder', 'frustumCulled', 'layers'];
Object.assign(KINDS, { bmode: (r: Rng) => ({ k: 'val' as const, v: r.pick(['attached', 'detached', 'attached', 'bogus']) }) });

describe('InstancedMesh differential', () => {
  surface('InstancedMesh', false);
  ownKeys('InstancedMesh', [undefined, undefined, 2], MESH_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'InstancedMesh', covers: 'InstancedMesh', init: 'ob.InstancedMesh',
    methods: {
      ...RAYCASTABLE_BASE_METHODS, copy: 'ob.InstancedMesh | ob.InstancedMesh bool', computeBoundingBox: '', computeBoundingSphere: '', getColorAt: 'iid c', getMatrixAt: 'iid m4',
      getMorphAt: 'iid morphobj', setColorAt: 'iid c', setMatrixAt: 'iid m4', setMorphAt: 'iid morphobj', updateMorphTargets: '', dispose: '',
      '=count': 'bi', '=boundingBox': 'b3 | nul', '=boundingSphere': 'sp | nul',
    },
    iterations: 80, chains: 30,
  });
});

describe('SkinnedMesh differential', () => {
  surface('SkinnedMesh', false);
  ownKeys('SkinnedMesh', [], MESH_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'SkinnedMesh', covers: 'SkinnedMesh', init: 'ob.SkinnedMesh',
    methods: {
      ...RAYCASTABLE_BASE_METHODS, copy: 'ob.SkinnedMesh | ob.SkinnedMesh bool', bind: 'ob.Skeleton | ob.Skeleton m4', pose: '', normalizeSkinWeights: '',
      applyBoneTransform: 'bi v3 | bi v4', computeBoundingBox: '', computeBoundingSphere: '', getVertexPosition: 'bi v3',
      updateMatrixWorld: 'bool | ', '=bindMode': 'bmode', '=skeleton': 'ob.Skeleton', '=bindMatrix': 'm4',
    },
    iterations: 80, chains: 30,
  });
});

const BATCH_COMMON: Record<string, string> = {
  ...RAYCASTABLE_BASE_METHODS, copy: 'ob.BatchedMesh | ob.BatchedMesh bool', validateInstanceId: 'iid', validateGeometryId: 'iid', setCustomSort: 'sortfn',
  computeBoundingBox: '', computeBoundingSphere: '', addInstance: 'iid', deleteGeometry: 'iid', deleteInstance: 'iid', optimize: '',
  getBoundingBoxAt: 'iid b3', getBoundingSphereAt: 'iid sp', setMatrixAt: 'iid m4', getMatrixAt: 'iid m4', setColorAt: 'iid c | iid v4',
  getColorAt: 'iid c | iid v4', setVisibleAt: 'iid bool', getVisibleAt: 'iid', setGeometryIdAt: 'iid iid', getGeometryIdAt: 'iid',
  getGeometryRangeAt: 'iid | iid ibdata', setInstanceCount: 'maxn', setGeometrySize: 'maxn maxn', dispose: '',
  _initMatricesTexture: '', _initIndirectTexture: '', _initColorsTexture: '',
  _updateDrawParameters: 'cm.PerspectiveCamera geo bmaterial | cm.OrthographicCamera geo bmaterial | cm.ArrayCamera geo bmaterial',
  onBeforeRender: 'brenderer sc cm.PerspectiveCamera geo bmaterial | brenderer sc cm.OrthographicCamera geo bmaterial',
  onBeforeShadow: 'brenderer sc cm.PerspectiveCamera cm.PerspectiveCamera geo bmaterial',
  '?maxInstanceCount': '', '?instanceCount': '', '?unusedVertexCount': '', '?unusedIndexCount': '',
  '=perObjectFrustumCulled': 'bool', '=sortObjects': 'bool', '=boundingBox': 'b3 | nul', '=boundingSphere': 'sp | nul',
};
Object.assign(KINDS, { sc: () => ({ k: 'val' as const, v: {} }) });

describe('BatchedMesh differential', () => {
  surface('BatchedMesh', false);
  ownKeys('BatchedMesh', [4, 100], MESH_DESCRIPTOR_DEVIATIONS);
  ownKeys('BatchedMesh', [4, 100, 50], MESH_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'BatchedMesh (indexed)', covers: 'BatchedMesh', init: 'ob.BatchedMesh',
    methods: {
      ...BATCH_COMMON, addGeometry: 'ob.BatchGeoIndexed | ob.BatchGeoIndexed iid iid | ob.BatchGeoPlain', setGeometryAt: 'iid ob.BatchGeoIndexed | iid ob.BatchGeoPlain',
      _initializeGeometry: 'ob.BatchGeoIndexed', _validateGeometry: 'ob.BatchGeoIndexed | ob.BatchGeoPlain',
    },
    iterations: 80, chains: 30,
  });
  differential({
    name: 'BatchedMesh (non-indexed)', init: 'ob.BatchedMeshPlain',
    methods: {
      ...BATCH_COMMON, copy: 'ob.BatchedMeshPlain', addGeometry: 'ob.BatchGeoPlain | ob.BatchGeoPlain iid iid | ob.BatchGeoIndexed', setGeometryAt: 'iid ob.BatchGeoPlain',
      _initializeGeometry: 'ob.BatchGeoPlain', _validateGeometry: 'ob.BatchGeoPlain | ob.BatchGeoIndexed',
    },
    iterations: 80, chains: 30,
  });
});

describe('Mesh-family raycast fixtures', () => {
  // the differential tests are only worth something if the random rays hit the random objects often enough
  for (const cls of ['InstancedMesh', 'SkinnedMesh', 'BatchedMesh']) {
    it(`${cls}: random rays hit random ${cls} objects`, () => {
      let hits = 0;
      const warn = console.warn, error = console.error;
      console.warn = () => {};
      console.error = () => {};
      try {
        for (let seed = 1; seed <= 400; seed++) {
          const r = new Rng(seed);
          const object = build(REAL, KINDS[`ob.${cls}`]!(r)) as { raycast(rc: unknown, out: unknown[]): void };
          const rc = build(REAL, KINDS.rc!(r));
          const out: unknown[] = [];
          try { object.raycast(rc, out); } catch { /* an unbound skeleton or similar throws in three too */ }
          hits += out.length;
        }
      } finally { console.warn = warn; console.error = error; }
      expect(hits).toBeGreaterThan(20);
    });
  }
});
