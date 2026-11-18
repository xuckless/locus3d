// Differential tests for Box2/Box3/Sphere/Plane/Ray/Line3/Triangle/Frustum/FrustumArray vs three@0.187.0, compared bit-for-bit.
// Out-of-scope arguments (Object3D trees, ArrayCamera, BufferAttribute) are real three objects handed to both implementations.
import { describe } from 'vitest';
import { differential, nums, surface } from './diff-harness.ts';


describe('Box2 differential', () => {
  surface('Box2');
  differential({
    name: 'Box2', covers: 'Box2', init: 'b2',
    methods: {
      set: 'v2 v2', setFromPoints: 'v2a', setFromCenterAndSize: 'v2 v2', clone: '', copy: 'b2', makeEmpty: '', isEmpty: '',
      getCenter: 'v2', getSize: 'v2', expandByPoint: 'v2', expandByVector: 'v2', expandByScalar: 'n', containsPoint: 'v2',
      containsBox: 'b2', getParameter: 'v2 v2', intersectsBox: 'b2', clampPoint: 'v2 v2', distanceToPoint: 'v2', intersect: 'b2',
      union: 'b2', translate: 'v2', equals: 'b2',
    },
  });
});

describe('Box3 differential', () => {
  surface('Box3');
  differential({
    name: 'Box3', covers: 'Box3', init: 'b3',
    covered: { setFromObject: 'tested in "Box3 (Object3D)" with real three objects', expandByObject: 'same' },
    methods: {
      set: 'v3 v3', setFromArray: 'arr', setFromBufferAttribute: 'attr3', setFromPoints: 'v3a', setFromCenterAndSize: 'v3 v3',
      clone: '', copy: 'b3', makeEmpty: '', isEmpty: '', getCenter: 'v3', getSize: 'v3', expandByPoint: 'v3', expandByVector: 'v3',
      expandByScalar: 'n', containsPoint: 'v3', containsBox: 'b3', getParameter: 'v3 v3', intersectsBox: 'b3', intersectsSphere: 'sp',
      intersectsPlane: 'pl', intersectsTriangle: 'tri', clampPoint: 'v3 v3', distanceToPoint: 'v3', getBoundingSphere: 'sp', intersect: 'b3',
      union: 'b3', applyMatrix4: 'm4', translate: 'v3', equals: 'b3', toJSON: '', fromJSON: 'b3json',
    },
  });
  differential({
    name: 'Box3 (Object3D)', covers: undefined, init: 'b3', iterations: 150, chains: 12,
    methods: { setFromObject: 'o3 | o3 bool', expandByObject: 'o3 | o3 bool' },
  });
});

describe('Sphere differential', () => {
  surface('Sphere');
  differential({
    name: 'Sphere', covers: 'Sphere', init: 'sp',
    methods: {
      set: 'v3 n', setFromPoints: 'v3a | v3a v3', copy: 'sp', isEmpty: '', makeEmpty: '', containsPoint: 'v3', distanceToPoint: 'v3',
      intersectsSphere: 'sp', intersectsBox: 'b3', intersectsPlane: 'pl', clampPoint: 'v3 v3', getBoundingBox: 'b3', applyMatrix4: 'm4',
      translate: 'v3', expandByPoint: 'v3', union: 'sp', equals: 'sp', clone: '', toJSON: '', fromJSON: 'spjson',
    },
  });
});

describe('Plane differential', () => {
  surface('Plane');
  differential({
    name: 'Plane', covers: 'Plane', init: 'pl',
    methods: {
      set: 'v3 n', setComponents: nums(4), setFromNormalAndCoplanarPoint: 'v3 v3', setFromCoplanarPoints: 'v3 v3 v3', copy: 'pl',
      normalize: '', negate: '', distanceToPoint: 'v3', distanceToSphere: 'sp', projectPoint: 'v3 v3',
      intersectLine: 'l3 v3 | l3 v3 clampOpt', intersectsLine: 'l3', intersectsBox: 'b3', intersectsSphere: 'sp', coplanarPoint: 'v3',
      applyMatrix4: 'm4 | m4 m3', translate: 'v3', equals: 'pl', clone: '', toJSON: '', fromJSON: 'pljson',
    },
  });
});

describe('Ray differential', () => {
  surface('Ray');
  differential({
    name: 'Ray', covers: 'Ray', init: 'ray',
    methods: {
      set: 'v3 v3', copy: 'ray', at: 'n v3', lookAt: 'v3', recast: 'n', closestPointToPoint: 'v3 v3', distanceToPoint: 'v3',
      distanceSqToPoint: 'v3', distanceSqToSegment: 'v3 v3 | v3 v3 v3 | v3 v3 v3 v3', intersectSphere: 'sp v3', intersectsSphere: 'sp',
      distanceToPlane: 'pl', intersectPlane: 'pl v3', intersectsPlane: 'pl', intersectBox: 'b3 v3', intersectsBox: 'b3',
      intersectTriangle: 'v3 v3 v3 bool v3', applyMatrix4: 'm4', equals: 'ray', clone: '',
    },
    iterations: 1500,
  });
});

describe('Line3 differential', () => {
  surface('Line3');
  differential({
    name: 'Line3', covers: 'Line3', init: 'l3',
    methods: {
      set: 'v3 v3', copy: 'l3', getCenter: 'v3', delta: 'v3', distanceSq: '', distance: '', at: 't v3',
      closestPointToPointParameter: 'v3 bool', closestPointToPoint: 'v3 bool v3', distanceSqToLine3: 'l3 | l3 v3 v3', applyMatrix4: 'm4',
      equals: 'l3', clone: '',
    },
  });
});

const attrIdx = 'attr2 idx3 idx3 idx3 v3 v2 | attr3 idx3 idx3 idx3 v3 v3 | attr4 idx3 idx3 idx3 v3 v4';
describe('Triangle differential', () => {
  surface('Triangle');
  differential({
    name: 'Triangle', covers: 'Triangle', init: 'tri',
    methods: {
      set: 'v3 v3 v3', setFromPointsAndIndices: 'v3a ai ai ai', setFromAttributeAndIndices: 'attr3 idx3 idx3 idx3', clone: '', copy: 'tri',
      getArea: '', getMidpoint: 'v3', getNormal: 'v3', getPlane: 'pl', getBarycoord: 'v3 v3',
      getInterpolation: 'v3 v2 v2 v2 v2 | v3 v3 v3 v3 v3 | v3 v4 v4 v4 v4', containsPoint: 'v3', isFrontFacing: 'v3', intersectsBox: 'b3',
      closestPointToPoint: 'v3 v3', equals: 'tri',
    },
  });
  differential({
    name: 'Triangle statics', init: null, owner: (lib) => lib.Triangle,
    methods: {
      getNormal: 'v3 v3 v3 v3', getBarycoord: 'v3 v3 v3 v3 v3', containsPoint: 'v3 v3 v3 v3',
      getInterpolation: 'v3 v3 v3 v3 v2 v2 v2 v2 | v3 v3 v3 v3 v3 v3 v3 v3 | v3 v3 v3 v3 v4 v4 v4 v4',
      getInterpolatedAttribute: attrIdx, isFrontFacing: 'v3 v3 v3 v3',
    },
  });
});

describe('Frustum differential', () => {
  surface('Frustum');
  differential({
    name: 'Frustum', covers: 'Frustum', init: 'fr',
    methods: {
      set: 'pl pl pl pl pl pl', copy: 'fr', setFromProjectionMatrix: 'm4 | m4 csys | m4 csys bool', intersectsSphere: 'sp', intersectsBox: 'b3',
      containsPoint: 'v3', clone: '',
    },
    covered: { intersectsObject: 'tested in "Frustum (Object3D)" with real three objects', intersectsSprite: 'same' },
  });
  differential({
    name: 'Frustum (Object3D)', init: 'fr', iterations: 150, chains: 12,
    methods: { intersectsObject: 'o3', intersectsSprite: 'spr' },
  });
});

describe('FrustumArray differential', () => {
  surface('FrustumArray');
  differential({
    name: 'FrustumArray', covers: 'FrustumArray', init: 'fra',
    methods: {
      setFromArrayCamera: 'acam', getFrustum: 'ii', intersectsSphere: 'sp', intersectsBox: 'b3', containsPoint: 'v3', copy: 'fra', clone: '',
    },
    covered: { intersectsObject: 'tested in "FrustumArray (Object3D)" with real three objects', intersectsSprite: 'same' },
  });
  differential({
    name: 'FrustumArray (Object3D)', init: 'fra', iterations: 150, chains: 12,
    methods: { intersectsObject: 'o3', intersectsSprite: 'spr' },
  });
});
