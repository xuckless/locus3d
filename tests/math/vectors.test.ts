// Differential tests for Vector2/3/4: identical random operation sequences vs three@0.187.0, compared bit-for-bit.
import { describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';

const common = {
  setScalar: 'n', setComponent: 'idx n', getComponent: 'idx', clone: '', copy: 'V', add: 'V', addScalar: 'n', addVectors: 'V V',
  addScaledVector: 'V n', sub: 'V', subScalar: 'n', subVectors: 'V V', multiply: 'V', multiplyScalar: 'n', divide: 'V', divideScalar: 'n',
  min: 'V', max: 'V', clamp: 'V V', clampScalar: 'n n', clampLength: 'n n', floor: '', ceil: '', round: '', roundToZero: '', negate: '',
  dot: 'V', lengthSq: '', length: '', manhattanLength: '', normalize: '', setLength: 'n', lerp: 'V t', lerpVectors: 'V V t',
  equals: 'V', fromArray: 'arr | arr off', toArray: ' | tgt | tgt off | f32 | f32 off', random: '', '[iter]': '',
} as const;

const withKind = (table: Record<string, string>, kind: string, idx: string, attr: string): Record<string, string> =>
  Object.fromEntries(Object.entries(table).map(([k, v]) => [k, v.replace(/\bV\b/g, kind).replace(/\bidx\b/g, idx)]).concat([['fromBufferAttribute', `${attr} ai`]]));

describe('Vector2 differential', () => {
  surface('Vector2');
  differential({
    name: 'Vector2', covers: 'Vector2', init: 'v2',
    methods: {
      ...withKind(common, 'v2', 'idx2', 'attr2'),
      set: 'n n', setX: 'n', setY: 'n', applyMatrix3: 'm3', cross: 'v2', angle: '', angleTo: 'v2', distanceTo: 'v2',
      distanceToSquared: 'v2', manhattanDistanceTo: 'v2', rotateAround: 'v2 ang', '=x': 'n', '=y': 'n', '=width': 'n', '=height': 'n',
    },
  });
});

describe('Vector3 differential', () => {
  surface('Vector3');
  differential({
    name: 'Vector3', covers: 'Vector3', init: 'v3',
    methods: {
      ...withKind(common, 'v3', 'idx3', 'attr3'),
      set: 'n n n | n n', setX: 'n', setY: 'n', setZ: 'n', multiplyVectors: 'v3 v3', applyEuler: 'e', applyAxisAngle: 'v3 ang',
      applyMatrix3: 'm3', applyNormalMatrix: 'm3', applyMatrix4: 'm4', applyQuaternion: 'q', project: 'cam', unproject: 'cam',
      transformDirection: 'm4', cross: 'v3', crossVectors: 'v3 v3', projectOnVector: 'v3', projectOnPlane: 'v3', reflect: 'v3',
      angleTo: 'v3', distanceTo: 'v3', distanceToSquared: 'v3', manhattanDistanceTo: 'v3', setFromSpherical: 'sph',
      setFromSphericalCoords: 'n n n', setFromCylindrical: 'cyl', setFromCylindricalCoords: 'n n n', setFromMatrixPosition: 'm4',
      setFromMatrixScale: 'm4', setFromMatrixColumn: 'm4 idx3', setFromMatrix3Column: 'm3 idx3', setFromEuler: 'e', setFromColor: 'c',
      randomDirection: '', '=x': 'n', '=y': 'n', '=z': 'n',
    },
  });
});

describe('Vector4 differential', () => {
  surface('Vector4');
  differential({
    name: 'Vector4', covers: 'Vector4', init: 'v4',
    methods: {
      ...withKind(common, 'v4', 'idx4', 'attr4'),
      set: 'n n n n', setX: 'n', setY: 'n', setZ: 'n', setW: 'n', applyMatrix4: 'm4', setAxisAngleFromQuaternion: 'q',
      setAxisAngleFromRotationMatrix: 'm4', setFromMatrixPosition: 'm4', '=x': 'n', '=y': 'n', '=z': 'n', '=w': 'n', '=width': 'n', '=height': 'n',
    },
  });
});
