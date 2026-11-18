// Differential tests for Color, ColorManagement and MathUtils vs three@0.187.0, compared bit-for-bit.
import { afterEach, describe, expect, it } from 'vitest';
import { differential, surface, firstDiff, snap, LOCUS, REAL, build, type Lib } from './diff-harness.ts';

const colorMethods = {
  set: 'c | hex | str | n n n | n n n | ', setScalar: 'n', setHex: 'hex | hex cs', setRGB: 'n n n | n n n cs', setHSL: 'n n n | n n n cs',
  setStyle: 'str | str cs', setColorName: 'cname | cname cs', clone: '', copy: 'c', copySRGBToLinear: 'c', copyLinearToSRGB: 'c',
  convertSRGBToLinear: '', convertLinearToSRGB: '', getHex: ' | cs', getHexString: ' | cs', getHSL: 'hsl | hsl cs', getRGB: 'rgb | rgb cs',
  getStyle: ' | cs', offsetHSL: 'n n n', add: 'c', addColors: 'c c', addScalar: 'n', sub: 'c', multiply: 'c', multiplyScalar: 'n',
  lerp: 'c t', lerpColors: 'c c t', lerpHSL: 'c t', setFromVector3: 'v3', applyMatrix3: 'm3', equals: 'c',
  fromArray: 'arr | arr off', toArray: ' | tgt | tgt off | f32 | f32 off', fromBufferAttribute: 'attr3 ai', toJSON: '', '[iter]': '',
};

const setManaged = (enabled: boolean) => (lib: Lib) => { lib.ColorManagement.enabled = enabled; };

describe('Color differential', () => {
  afterEach(() => { setManaged(true)(REAL); setManaged(true)(LOCUS); });
  surface('Color');
  differential({ name: 'Color', covers: 'Color', init: 'c', methods: colorMethods });
  differential({ name: 'Color (ColorManagement disabled)', init: 'c', methods: colorMethods, beforeEach: setManaged(false) });
});

describe('ColorManagement differential', () => {
  differential({
    name: 'ColorManagement', init: null, owner: (lib) => lib.ColorManagement,
    methods: {
      convert: 'c cs cs', workingToColorSpace: 'c cs', colorSpaceToWorking: 'c cs', getPrimaries: 'cs', getTransfer: 'cs',
      getToneMappingMode: 'cs', getLuminanceCoefficients: 'v3 | v3 cs', _getMatrix: 'm3 cs cs', _getDrawingBufferColorSpace: 'cs',
      _getUnpackColorSpace: ' | cs',
    },
  });

  it('define() registers a color space that convert() uses identically (display-p3 definition from three)', () => {
    const def = (lib: Lib) => {
      const M3 = lib.Matrix3 as unknown as new () => { set(...n: number[]): unknown };
      const toXYZ = new M3().set(0.4865709, 0.2656677, 0.1982173, 0.2289746, 0.6917385, 0.0792869, 0, 0.0451134, 1.0439444);
      const fromXYZ = new M3().set(2.4934969, -0.9313836, -0.4027108, -0.8294890, 1.7626641, 0.0236247, 0.0358458, -0.0761724, 0.9568845);
      const cm = lib.ColorManagement as unknown as { define(d: Record<string, unknown>): void };
      cm.define({ 'display-p3': { primaries: [0.68, 0.32, 0.265, 0.69, 0.15, 0.06], whitePoint: [0.3127, 0.329], transfer: 'srgb', toXYZ, fromXYZ,
        luminanceCoefficients: [0.2289, 0.6917, 0.0793], outputColorSpaceConfig: { drawingBufferColorSpace: 'display-p3' } } });
    };
    def(REAL); def(LOCUS);
    for (const [src, dst] of [['srgb', 'display-p3'], ['display-p3', 'srgb-linear'], ['display-p3', 'display-p3']] as const) {
      const convert = (lib: Lib) => {
        const c = build(lib, { k: 'obj', cls: 'c', d: [0.2, 0.5, 0.9] });
        (lib.ColorManagement as unknown as { convert(c: unknown, s: string, t: string): unknown }).convert(c, src, dst);
        return snap(c);
      };
      expect(firstDiff(convert(REAL), convert(LOCUS)), `${src} -> ${dst}`).toBeUndefined();
    }
  });
});

describe('MathUtils differential', () => {
  differential({
    name: 'MathUtils', init: null, owner: (lib) => lib.MathUtils, iterations: 600,
    methods: {
      generateUUID: '', clamp: 'n n n', euclideanModulo: 'n n', mapLinear: 'n n n n n', inverseLerp: 'n n n', lerp: 'n n t',
      damp: 'n n p p', pingpong: 'n | n p', smoothstep: 'n n n', smootherstep: 'n n n', randInt: 'n n', randFloat: 'n n',
      randFloatSpread: 'n', seededRandom: ' | n', degToRad: 'n', radToDeg: 'n', isPowerOfTwo: 'n', ceilPowerOfTwo: 'p',
      floorPowerOfTwo: 'p', setQuaternionFromProperEuler: 'q ang ang ang proper', normalize: 'n ta', denormalize: 'n ta',
    },
  });
});
