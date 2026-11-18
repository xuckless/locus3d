// Differential tests for Spherical, Cylindrical and SphericalHarmonics3 vs three@0.187.0, compared bit-for-bit.
import { describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';

describe('Spherical differential', () => {
  surface('Spherical');
  differential({
    name: 'Spherical', covers: 'Spherical', init: 'sph3',
    methods: { set: 'n n n', copy: 'sph3', makeSafe: '', setFromVector3: 'v3', setFromCartesianCoords: 'n n n', clone: '' },
  });
});

describe('Cylindrical differential', () => {
  surface('Cylindrical');
  differential({
    name: 'Cylindrical', covers: 'Cylindrical', init: 'cyl3',
    methods: { set: 'n n n', copy: 'cyl3', setFromVector3: 'v3', setFromCartesianCoords: 'n n n', clone: '' },
  });
});

describe('SphericalHarmonics3 differential', () => {
  surface('SphericalHarmonics3');
  differential({
    name: 'SphericalHarmonics3', covers: 'SphericalHarmonics3', init: 'sh3',
    methods: {
      set: 'v3a9', zero: '', getAt: 'v3 v3', getIrradianceAt: 'v3 v3', add: 'sh3', addScaledSH: 'sh3 n', scale: 'n', lerp: 'sh3 t', equals: 'sh3',
      copy: 'sh3', clone: '', fromArray: 'arr | arr off | f32', toArray: ' | tgt | tgt off | f32 | f32 off',
    },
  });
  differential({
    name: 'SphericalHarmonics3 statics', init: null, owner: (lib) => lib.SphericalHarmonics3,
    methods: { getBasisAt: 'v3 tgt' },
  });
});
