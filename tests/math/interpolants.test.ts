// Differential tests for Interpolant and its subclasses vs three@0.187.0 (search state `_cachedIndex` and result buffers included).
import { describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';

const base = {
  evaluate: 'tpp', getSettings_: '', copySampleValue_: 'ii', interpolate_: 'ii n n n', intervalChanged_: 'ii n n',
};

describe('Interpolant differential', () => {
  surface('Interpolant', false);
  differential({ name: 'Interpolant', covers: 'Interpolant', init: 'ipo', methods: base });
});

for (const [name, kind] of [['LinearInterpolant', 'lin'], ['DiscreteInterpolant', 'dis'], ['QuaternionLinearInterpolant', 'qli']] as const) {
  describe(`${name} differential`, () => {
    surface(name, false);
    differential({ name, covers: name, init: kind, methods: base });
  });
}

describe('CubicInterpolant differential', () => {
  surface('CubicInterpolant', false);
  differential({ name: 'CubicInterpolant', covers: 'CubicInterpolant', init: 'cub', methods: { ...base, '=settings': 'cubset' } });
});

describe('BezierInterpolant differential', () => {
  surface('BezierInterpolant', false);
  differential({ name: 'BezierInterpolant', covers: 'BezierInterpolant', init: 'bez', methods: { ...base, '=inTangents': 'tangn', '=outTangents': 'tangn' } });
});
