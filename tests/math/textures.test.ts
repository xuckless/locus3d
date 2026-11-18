// Differential tests for the texture classes (Texture, TextureSource, Source and all subclasses) vs three@0.187.0, with DOM fakes for the DOM-dependent paths.
import { afterAll, describe, expect, it } from 'vitest';
import { differential, LISTENER_METHODS, surface } from './diff-harness.ts';
import type { Subject } from './diff-harness.ts';
import { REAL, LOCUS } from './diff-harness.ts';
import { installFakeDom, uninstallFakeDom } from './fake-dom.ts';

installFakeDom();
afterAll(uninstallFakeDom);


/** Every member of three's Texture (width/height/depth are getters, snapshotted as accessors after every step). */
const textureMethods = (self: string) => ({
  updateMatrix: '', addUpdateRange: 'n n', clearUpdateRanges: '', clone: '', copy: `${self} | txany`, setValues: 'tvals',
  toJSON: 'meta', dispose: '', transformUv: 'v2', '=needsUpdate': 'bool', '=needsPMREMUpdate': 'bool', '=image': 'dimg',
  '=name': 'sstr', '=rotation': 'n', '=matrixAutoUpdate': 'bool', '=flipY': 'bool', '=mapping': 'off',
  ...LISTENER_METHODS,
});
const covered = { width: 'getter, snapshotted after every step', height: 'getter, snapshotted after every step', depth: 'getter, snapshotted after every step' };

const subject = (name: string, extra: Record<string, string> = {}, over: Partial<Subject> = {}): Subject => ({
  name, covers: name, covered, init: `tx.${name}`, methods: { ...textureMethods(`tx.${name}`), ...extra },
  // every step snapshots whole textures (source, matrix, vectors), so fewer iterations than the math subjects
  iterations: 120, chains: 50, ids: true, ...over,
});

describe('TextureSource differential', () => {
  surface('TextureSource', false);
  differential({
    name: 'TextureSource', covers: 'TextureSource', init: 'tsrc', ids: true, chains: 60,
    methods: { getSize: 'v3', '=needsUpdate': 'bool', toJSON: 'meta', '=data': 'dimg', '=dataReady': 'bool' },
  });
  surface('Source', false);
  differential({
    name: 'Source', covers: 'Source', init: 'tsrcd', ids: true, chains: 60,
    methods: { getSize: 'v3', '=needsUpdate': 'bool', toJSON: 'meta', '=data': 'dimg' },
  });
});

describe('Texture differential', () => {
  surface('Texture', false); // instance JSON embeds a random uuid
  differential(subject('Texture'));
});

describe('Texture statics', () => {
  it('DEFAULT_IMAGE / DEFAULT_MAPPING / DEFAULT_ANISOTROPY changes are honoured by new textures like three', () => {
    const seen = (lib: typeof REAL) => {
      const T = lib.Texture as unknown as { new (): Record<string, unknown>; DEFAULT_IMAGE: unknown; DEFAULT_MAPPING: number; DEFAULT_ANISOTROPY: number };
      const saved = [T.DEFAULT_IMAGE, T.DEFAULT_MAPPING, T.DEFAULT_ANISOTROPY] as const;
      T.DEFAULT_IMAGE = { width: 3, height: 5, depth: 2 };
      T.DEFAULT_MAPPING = 301;
      T.DEFAULT_ANISOTROPY = 8;
      const t = new T();
      const out = [t.mapping, t.anisotropy, t.isArrayTexture, t.width, t.height, t.depth];
      [T.DEFAULT_IMAGE, T.DEFAULT_MAPPING, T.DEFAULT_ANISOTROPY] = saved;
      return out;
    };
    expect(seen(LOCUS)).toEqual(seen(REAL));
  });
});

describe('texture subclasses differential', () => {
  const layers = { addLayerUpdate: 'n', clearLayerUpdates: '' };
  const wrapR = { '=wrapR': 'off' };
  for (const [name, extra] of [
    ['CanvasTexture', {}],
    ['DataTexture', {}],
    ['Data3DTexture', wrapR],
    ['DataArrayTexture', { ...layers, ...wrapR }],
    ['CubeTexture', { '=images': 'cubeimgs' }],
    ['DepthTexture', { '=compareFunction': 'cmpfn' }],
    ['CubeDepthTexture', { '=compareFunction': 'cmpfn', '=images': 'cubeimgs' }],
    ['CompressedTexture', {}],
    ['CompressedArrayTexture', { ...layers, ...wrapR }],
    ['CompressedCubeTexture', {}],
    ['FramebufferTexture', {}],
    ['ExternalTexture', { '=sourceTexture': 'gpu' }],
  ] as [string, Record<string, string>][]) {
    describe(`${name} differential`, () => {
      surface(name, false);
      // cube classes carry six images per snapshot, which makes long chains slow
      differential(subject(name, extra, name.startsWith('Cube') ? { chains: 30 } : {}));
    });
  }

  describe('VideoTexture differential', () => {
    surface('VideoTexture', false);
    // `image.fire` plays a decoded frame of the fake video (three's requestVideoFrameCallback path); `image.cancelVideoFrameCallback` cancels one.
    differential(subject('VideoTexture', { update: '', 'image.fire': '', 'image.cancelVideoFrameCallback': 'off', '=image': 'dimg' }));
  });

  describe('VideoFrameTexture differential', () => {
    surface('VideoFrameTexture', false);
    differential(subject('VideoFrameTexture', { update: '', setFrame: 'vframe', 'image.fire': '' }));
  });

  describe('HTMLTexture differential', () => {
    surface('HTMLTexture', false);
    // `image.parentNode.paint` fires the parent's paint callback (the experimental requestPaint path).
    differential(subject('HTMLTexture', { 'image.parentNode.paint': '' }));
  });
});

describe('DepthTexture constructor guard', () => {
  it('throws three\'s error for a non-depth format, in every depth texture class', () => {
    for (const name of ['DepthTexture']) {
      const run = (lib: typeof REAL) => { try { new (lib[name as keyof typeof lib] as new (...a: unknown[]) => unknown)(1, 1, undefined, undefined, undefined, undefined, undefined, undefined, undefined, 1023); } catch (e) { return String(e); } return 'no error'; };
      expect(run(LOCUS)).toBe(run(REAL));
      expect(run(REAL)).toContain('format must be either');
    }
    const cube = (lib: typeof REAL) => { try { new (lib.CubeDepthTexture as new (...a: unknown[]) => unknown)(1, undefined, undefined, undefined, undefined, undefined, undefined, undefined, 1023); } catch (e) { return String(e); } return 'no error'; };
    expect(cube(LOCUS)).toBe(cube(REAL));
  });
});
