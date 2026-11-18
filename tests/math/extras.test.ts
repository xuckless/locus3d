// Differential tests for extras (curves, paths, shapes, ShapeUtils, Earcut, DataUtils, TextureUtils, Controls) vs three@0.187.0.
import { describe } from 'vitest';
import { differential, surface } from './diff-harness.ts';

/** Methods every Curve has (inherited ones included, so subclasses exercise the base paths through their own getPoint). */
const curveMethods = (vec: 'v2' | 'v3', self: string, json: string) => ({
  getPoint: `t | t ${vec}`, getPointAt: `u | u ${vec}`, getPoints: 'div | ', getSpacedPoints: 'div | ', getLength: '', getLengths: 'div | ',
  updateArcLengths: '', getUtoTmapping: 'u | u n', getTangent: `t | t ${vec}`, getTangentAt: `u | u ${vec}`,
  computeFrenetFrames: 'seg | seg bool', clone: '', copy: self, toJSON: '', fromJSON: json,
  '=arcLengthDivisions': 'div', '=needsUpdate': 'bool',
});

const CURVES: [name: string, init: string, vec: 'v2' | 'v3', json: string][] = [
  ['LineCurve', 'lc', 'v2', 'lcj'], ['LineCurve3', 'lc3', 'v3', 'lc3j'],
  ['QuadraticBezierCurve', 'qb', 'v2', 'qbj'], ['QuadraticBezierCurve3', 'qb3', 'v3', 'qb3j'],
  ['CubicBezierCurve', 'cb', 'v2', 'cbj'], ['CubicBezierCurve3', 'cb3', 'v3', 'cb3j'],
  ['EllipseCurve', 'ell', 'v2', 'ellj'], ['ArcCurve', 'arc', 'v2', 'arcj'],
  ['SplineCurve', 'spl', 'v2', 'splj'], ['CatmullRomCurve3', 'cr3', 'v3', 'cr3j'],
];

describe('Curve differential', () => {
  surface('Curve');
  differential({ name: 'Curve', covers: 'Curve', init: 'crv', methods: curveMethods('v2', 'crv', 'crvj') });
});

for (const [name, init, vec, json] of CURVES) {
  describe(`${name} differential`, () => {
    surface(name);
    differential({ name, covers: name, init, methods: curveMethods(vec, init, json) });
  });
}

const pathMethods = (self: string, json: string) => ({
  ...curveMethods('v2', self, json),
  add: 'c2', closePath: '', getCurveLengths: '', '=autoClose': 'bool',
});

describe('CurvePath differential', () => {
  surface('CurvePath');
  differential({ name: 'CurvePath', covers: 'CurvePath', init: 'cpath', methods: pathMethods('cpath', 'cpathj') });
});

const drawing = {
  setFromPoints: 'v2a', moveTo: 'n n', lineTo: 'n n', quadraticCurveTo: 'n n n n', bezierCurveTo: 'n n n n n n', splineThru: 'v2a',
  arc: 'n n p sang sang bool | n n p sang sang', absarc: 'n n p sang sang bool | n n p sang sang',
  ellipse: 'n n p p sang sang bool n | n n p p sang sang', absellipse: 'n n p p sang sang bool n | n n p p sang sang',
};

describe('Path differential', () => {
  surface('Path');
  differential({ name: 'Path', covers: 'Path', init: 'path', methods: { ...pathMethods('path', 'pathj'), ...drawing } });
});

describe('Shape differential', () => {
  surface('Shape', false); // instance JSON embeds a random uuid
  differential({
    name: 'Shape', covers: 'Shape', init: 'shape',
    methods: { ...pathMethods('shape', 'shapej'), ...drawing, extractPoints: 'div', getPointsHoles: 'div' },
  });
});

describe('ShapePath differential', () => {
  surface('ShapePath');
  differential({
    name: 'ShapePath', covers: 'ShapePath', init: 'spath',
    methods: { moveTo: 'n n', lineTo: 'n n', quadraticCurveTo: 'n n n n', bezierCurveTo: 'n n n n n n', splineThru: 'v2a', toShapes: '' },
  });
});

describe('ShapeUtils differential', () => {
  surface('ShapeUtils', false);
  differential({ name: 'ShapeUtils', init: null, owner: (l) => l.ShapeUtils, methods: { area: 'v2a', isClockWise: 'v2a', triangulateShape: 'poly2 holes2' } });
});

describe('Earcut differential', () => {
  surface('Earcut', false);
  differential({ name: 'Earcut', init: null, owner: (l) => l.Earcut, methods: { triangulate: 'poly | poly holeidx | poly holeidx dim' } });
});

describe('DataUtils differential', () => {
  surface('DataUtils', false);
  differential({ name: 'DataUtils', init: null, owner: (l) => l.DataUtils, methods: { toHalfFloat: 'halfin', fromHalfFloat: 'half' } });
});

describe('TextureUtils differential', () => {
  surface('TextureUtils', false);
  differential({
    name: 'TextureUtils', init: null, owner: (l) => l.TextureUtils,
    methods: { contain: 'tex aspect', cover: 'tex aspect', fill: 'tex', getByteLength: 'n n pfmt ptype | p p pfmt ptype' },
  });
});

describe('Controls differential', () => {
  surface('Controls');
  differential({
    name: 'Controls', covers: 'Controls', init: 'ctl',
    methods: { connect: 'dom', disconnect: '', dispose: '', update: 'n | ' },
  });
});
