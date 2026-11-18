// Differential tests for Quaternion and Euler (onChange callbacks included) vs three@0.187.0, compared bit-for-bit.
import { describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';

const toArrays = ' | tgt | tgt off | f32 | f32 off';

describe('Quaternion differential', () => {
  surface('Quaternion');
  differential({
    name: 'Quaternion', covers: 'Quaternion', init: 'q',
    covered: { _onChange: 'every receiver registers a counting onChange hook; the counts are compared on each step', _onChangeCallback: 'same' },
    methods: {
      set: 'n n n n', clone: '', copy: 'q', setFromEuler: 'e | e bool', setFromAxisAngle: 'v3 ang', setFromRotationMatrix: 'm4',
      setFromUnitVectors: 'v3 v3', angleTo: 'q', rotateTowards: 'q p', identity: '', invert: '', conjugate: '', dot: 'q', lengthSq: '',
      length: '', normalize: '', multiply: 'q', premultiply: 'q', multiplyQuaternions: 'q q', slerp: 'q t', slerpQuaternions: 'q q t',
      random: '', equals: 'q', fromArray: 'arr | arr off', toArray: toArrays, fromBufferAttribute: 'attr4 ai', toJSON: '', '[iter]': '',
      '=x': 'n', '=y': 'n', '=z': 'n', '=w': 'n',
    },
  });
  differential({
    name: 'Quaternion statics', init: null, owner: (lib) => lib.Quaternion,
    methods: {
      slerpFlat: 'tgt off arr off arr off t | f32 off arr off arr off t',
      multiplyQuaternionsFlat: 'tgt off arr off arr off | f32 off arr off arr off',
    },
  });
});

describe('Euler differential', () => {
  surface('Euler');
  differential({
    name: 'Euler', covers: 'Euler', init: 'e',
    covered: { _onChange: 'every receiver registers a counting onChange hook; the counts are compared on each step', _onChangeCallback: 'same' },
    methods: {
      set: 'n n n | n n n ord', clone: '', copy: 'e', setFromRotationMatrix: 'm4 | m4 ord | m4 ord bool',
      setFromQuaternion: 'q | q ord | q ord bool', setFromVector3: 'v3 | v3 ord', reorder: 'ord', equals: 'e', fromArray: 'tuple',
      toArray: toArrays, '[iter]': '', '=x': 'n', '=y': 'n', '=z': 'n', '=order': 'ord',
    },
  });
});
