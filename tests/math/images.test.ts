// Differential tests for ImageUtils vs three@0.187.0, run against DOM fakes (canvas, image, bitmap, ImageData) and, separately, without any DOM.
import { afterAll, afterEach, beforeEach, describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';
import { installFakeDom, uninstallFakeDom } from './fake-dom.ts';

afterAll(uninstallFakeDom);

describe('ImageUtils differential (DOM fakes)', () => {
  beforeEach(installFakeDom);
  surface('ImageUtils', false);
  differential({
    // getDataURL covers data: URLs, canvases (returned as they are) and the shared scratch canvas (drawImage / putImageData);
    // sRGBToLinear covers the canvas path (getImageData / putImageData), raw typed-array data and the unsupported-type warning.
    name: 'ImageUtils', covers: 'ImageUtils', init: null, owner: (lib) => lib.ImageUtils,
    methods: { getDataURL: 'dimgi | dimgi sstr | dimg', sRGBToLinear: 'dimgi | dimg' },
    covered: {},
  });
});

describe('ImageUtils differential (no DOM)', () => {
  beforeEach(uninstallFakeDom);
  afterEach(installFakeDom);
  // without HTMLCanvasElement getDataURL returns `image.src`; sRGBToLinear skips the DOM branch and handles raw data only
  differential({
    name: 'ImageUtils (no DOM)', init: null, owner: (lib) => lib.ImageUtils,
    methods: { getDataURL: 'dimgi | dimg', sRGBToLinear: 'dimgi | dimg' },
  });
});

describe('texture sources and textures without a DOM', () => {
  beforeEach(uninstallFakeDom);
  afterEach(installFakeDom);
  // the `typeof HTMLVideoElement / VideoFrame / HTMLImageElement ... !== 'undefined'` guards of getSize and serializeImage fall through to the generic paths
  differential({
    name: 'TextureSource (no DOM)', init: 'tsrc', ids: true, methods: { getSize: 'v3', toJSON: 'meta', '=data': 'dimg' }, iterations: 150, chains: 40,
  });
  differential({
    name: 'Texture (no DOM)', init: 'tx.Texture', ids: true, methods: { toJSON: 'meta', clone: '', '=image': 'dimg' }, iterations: 100, chains: 30,
  });
});
