// Differential tests for the cameras vs three@0.187.0: every prototype member and property, on cameras detached, in a Group,
// and in a Group in a Scene, under random transforms, re-parenting and update calls. Compares matrix, matrixWorld,
// matrixWorldInverse and both projection matrices bit-for-bit (the harness snapshots every own key with Object.is).
// Deferred render updates (cameras settled lazily by a renderer) are covered by tests/math/cameras-render.test.ts.
import { describe, expect, it } from 'vitest';
import { differential, ownKeys, surface } from './diff-harness.ts';
import './camera-light-fixtures.ts';
import { OBJECT3D_DESCRIPTOR_DEVIATIONS, OBJECT3D_METHODS } from './object3d-methods.ts';
import { OrthographicCamera } from '../../js/src/cameras/OrthographicCamera.ts';

const CAMERA_METHODS: Record<string, string> = {
  ...OBJECT3D_METHODS,
  toJSON: ' | meta', copy: 'cm.Camera | cm.Camera bool',
  '?reversedDepth': '', '=reversedDepth': 'bool', '=coordinateSystem': 'csys', '=_reversedDepth': 'bool',
  '=matrixWorldInverse': 'm4', '=projectionMatrix': 'm4', '=projectionMatrixInverse': 'm4', '=viewport': 'v4',
};

const PERSPECTIVE_METHODS: Record<string, string> = {
  ...CAMERA_METHODS,
  copy: 'cm.PerspectiveCamera | cm.PerspectiveCamera bool',
  setFocalLength: 'focal', getFocalLength: '', getEffectiveFOV: '', getFilmWidth: '', getFilmHeight: '',
  getViewBounds: 'dist v2 v2', getViewSize: 'dist v2', setViewOffset: 'px px px px px px', clearViewOffset: '', updateProjectionMatrix: '',
  '=fov': 'n', '=zoom': 'p', '=near': 'p', '=far': 'p', '=focus': 'n', '=aspect': 'aspect', '=view': 'viewobj', '=filmGauge': 'p', '=filmOffset': 'n',
};

const ORTHOGRAPHIC_METHODS: Record<string, string> = {
  ...CAMERA_METHODS,
  copy: 'cm.OrthographicCamera | cm.OrthographicCamera bool',
  setViewOffset: 'px px px px px px', clearViewOffset: '', updateProjectionMatrix: '',
  '=zoom': 'p', '=view': 'viewobj', '=left': 'n', '=right': 'n', '=top': 'n', '=bottom': 'n', '=near': 'n', '=far': 'n',
};

/** Fresh-instance constructor arguments that exercise defaults and given values. */
const PERSPECTIVE_ARGS: unknown[][] = [[], [75, 16 / 9, 0.1, 300], [10, 2]];
const ORTHOGRAPHIC_ARGS: unknown[][] = [[], [-3, 3, 2, -2, 0.5, 40], [-1, 1]];

describe('Camera differential', () => {
  surface('Camera', false);
  ownKeys('Camera', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({ name: 'Camera', covers: 'Camera', init: 'cm.Camera', methods: CAMERA_METHODS, iterations: 100, chains: 50 });
});

describe('PerspectiveCamera differential', () => {
  surface('PerspectiveCamera', false);
  for (const args of PERSPECTIVE_ARGS) ownKeys('PerspectiveCamera', args, OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({ name: 'PerspectiveCamera', covers: 'PerspectiveCamera', init: 'cm.PerspectiveCamera', methods: PERSPECTIVE_METHODS, iterations: 100, chains: 50 });
});

describe('OrthographicCamera differential', () => {
  surface('OrthographicCamera', false);
  for (const args of ORTHOGRAPHIC_ARGS) ownKeys('OrthographicCamera', args, OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({ name: 'OrthographicCamera', covers: 'OrthographicCamera', init: 'cm.OrthographicCamera', methods: ORTHOGRAPHIC_METHODS, iterations: 100, chains: 50 });
});

describe('ArrayCamera differential', () => {
  surface('ArrayCamera', false);
  ownKeys('ArrayCamera', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'ArrayCamera', covers: 'ArrayCamera', init: 'cm.ArrayCamera',
    methods: { ...PERSPECTIVE_METHODS, copy: 'cm.ArrayCamera | cm.ArrayCamera bool', '=cameras': 'camlist', '=perCameraFrustumCulled': 'bool', '=isMultiViewCamera': 'bool' },
    iterations: 50, chains: 30,
  });
});

describe('StereoCamera differential', () => {
  surface('StereoCamera', false);
  ownKeys('StereoCamera');
  differential({
    name: 'StereoCamera', covers: 'StereoCamera', init: 'cm.StereoCamera',
    methods: { update: 'cm.PerspectiveCamera', '=aspect': 'aspect', '=eyeSep': 'p', '=type': 'sstr' },
    iterations: 100, chains: 50,
  });
});
