// Differential tests for Matrix2/3/4: identical random operation sequences vs three@0.187.0, compared bit-for-bit.
import { describe } from 'vitest';
import { differential, nums, surface } from './diff-harness.ts';

const arrays = 'arr | arr off';

describe('Matrix2 differential', () => {
  surface('Matrix2');
  differential({
    name: 'Matrix2', covers: 'Matrix2', init: 'm2',
    methods: { set: nums(4), identity: '', fromArray: arrays },
  });
});

describe('Matrix3 differential', () => {
  surface('Matrix3');
  differential({
    name: 'Matrix3', covers: 'Matrix3', init: 'm3',
    methods: {
      set: nums(9), identity: '', copy: 'm3', extractBasis: 'v3 v3 v3', setFromMatrix4: 'm4', multiply: 'm3', premultiply: 'm3',
      multiplyMatrices: 'm3 m3', multiplyScalar: 'n', determinant: '', invert: '', transpose: '', getNormalMatrix: 'm4',
      transposeIntoArray: 'tgt', setUvTransform: 'n n n n ang n n', scale: 'n n', rotate: 'ang', translate: 'n n',
      makeTranslation: 'n n | v2', makeRotation: 'ang', makeScale: 'n n', equals: 'm3', fromArray: arrays,
      toArray: ' | tgt | tgt off | f32 | f32 off', clone: '',
    },
  });
});

describe('Matrix4 differential', () => {
  surface('Matrix4');
  differential({
    name: 'Matrix4', covers: 'Matrix4', init: 'm4',
    methods: {
      set: nums(16), identity: '', clone: '', copy: 'm4', copyPosition: 'm4', setFromMatrix3: 'm3', extractBasis: 'v3 v3 v3',
      makeBasis: 'v3 v3 v3', extractRotation: 'm4', makeRotationFromEuler: 'e', makeRotationFromQuaternion: 'q', lookAt: 'v3 v3 v3',
      multiply: 'm4', premultiply: 'm4', multiplyMatrices: 'm4 m4', multiplyScalar: 'n', determinant: '', determinantAffine: '',
      transpose: '', setPosition: 'n n n | v3', invert: '', scale: 'v3', getMaxScaleOnAxis: '', makeTranslation: 'n n n | v3',
      makeRotationX: 'ang', makeRotationY: 'ang', makeRotationZ: 'ang', makeRotationAxis: 'v3 ang', makeScale: 'n n n',
      makeShear: nums(6), compose: 'v3 q v3', decompose: 'v3 q v3',
      makePerspective: 'n n n n p p | n n n n p p csys | n n n n p p csys bool',
      makeOrthographic: 'n n n n p p | n n n n p p csys | n n n n p p csys bool',
      equals: 'm4', fromArray: arrays, toArray: ' | tgt | tgt off | f32 | f32 off',
    },
  });
});
