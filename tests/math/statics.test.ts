// Constants, static members and the single sRGB transfer implementation vs three@0.187.0.
import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import * as C from '../../js/src/constants.ts';
import { Color } from '../../js/src/math/Color.ts';
import { Euler } from '../../js/src/math/Euler.ts';
import { ColorManagement, LinearToSRGB, SRGBToLinear } from '../../js/src/math/ColorManagement.ts';
import { MathUtils } from '../../js/src/math/MathUtils.ts';
import * as MathUtilsModule from '../../js/src/math/MathUtils.ts';

const T = THREE as unknown as Record<string, unknown>;
const OBJECT_CONSTANTS = ['MOUSE', 'TOUCH', 'TimestampQuery', 'InterpolationSamplingType', 'InterpolationSamplingMode', 'Compatibility', 'RenderObjectRefreshType'];

describe('constants', () => {
  const threeConstants = Object.keys(T).filter((k) => ['number', 'string'].includes(typeof T[k]) || OBJECT_CONSTANTS.includes(k)).sort();

  it('exports exactly the constants three exports, with equal values', () => {
    expect(Object.keys(C).sort()).toEqual(threeConstants);
    for (const k of threeConstants) expect((C as Record<string, unknown>)[k], k).toStrictEqual(T[k]);
  });
});

describe('statics', () => {
  it('Color.NAMES equals three', () => {
    expect(Color.NAMES).toStrictEqual(THREE.Color.NAMES);
    expect(Object.keys(Color.NAMES)).toEqual(Object.keys(THREE.Color.NAMES));
  });
  it('Euler.DEFAULT_ORDER equals three', () => {
    expect(Euler.DEFAULT_ORDER).toBe(THREE.Euler.DEFAULT_ORDER);
  });
  it('MathUtils object has the same keys, in order, as three and each key is the module export', () => {
    expect(Object.keys(MathUtils)).toEqual(Object.keys(THREE.MathUtils));
    for (const k of Object.keys(MathUtils)) expect((MathUtils as Record<string, unknown>)[k], k).toBe((MathUtilsModule as Record<string, unknown>)[k]);
  });
  it('sRGB transfer functions are bit-identical to three and are the one implementation used by Color', () => {
    for (let i = 0; i <= 2000; i++) {
      const c = i / 1000 - 0.1;
      // three does not export its transfer functions at runtime; Color.convert*() are thin wrappers over them.
      const lin = new THREE.Color(c, c, c).convertSRGBToLinear();
      const srgb = new THREE.Color(c, c, c).convertLinearToSRGB();
      expect(Object.is(SRGBToLinear(c), lin.r)).toBe(true);
      expect(Object.is(LinearToSRGB(c), srgb.r)).toBe(true);
    }
    const viaColor = new Color().setHex(0x336699).getHex();
    expect(viaColor).toBe(new THREE.Color().setHex(0x336699).getHex());
    expect(ColorManagement.workingColorSpace).toBe(THREE.ColorManagement.workingColorSpace);
  });
});
