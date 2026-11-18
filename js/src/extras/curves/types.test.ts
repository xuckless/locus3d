// Type-level test (checked by `pnpm typecheck`): each curve class and @types/three's declaration are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { ArcCurve } from './ArcCurve.ts';
import { CatmullRomCurve3 } from './CatmullRomCurve3.ts';
import { CubicBezierCurve } from './CubicBezierCurve.ts';
import { CubicBezierCurve3 } from './CubicBezierCurve3.ts';
import { EllipseCurve } from './EllipseCurve.ts';
import { LineCurve } from './LineCurve.ts';
import { LineCurve3 } from './LineCurve3.ts';
import { QuadraticBezierCurve } from './QuadraticBezierCurve.ts';
import { QuadraticBezierCurve3 } from './QuadraticBezierCurve3.ts';
import { SplineCurve } from './SplineCurve.ts';
import type { CurveType } from './CatmullRomCurve3.ts';
import * as Curves from './Curves.ts';

it('ArcCurve <-> THREE.ArcCurve', () => {
  const a: THREE.ArcCurve = new ArcCurve();
  const b: ArcCurve = new THREE.ArcCurve();
  expect([a, b]).toHaveLength(2);
});

it('CatmullRomCurve3 <-> THREE.CatmullRomCurve3', () => {
  const a: THREE.CatmullRomCurve3 = new CatmullRomCurve3();
  const b: CatmullRomCurve3 = new THREE.CatmullRomCurve3();
  expect([a, b]).toHaveLength(2);
});

it('CubicBezierCurve <-> THREE.CubicBezierCurve', () => {
  const a: THREE.CubicBezierCurve = new CubicBezierCurve();
  const b: CubicBezierCurve = new THREE.CubicBezierCurve();
  expect([a, b]).toHaveLength(2);
});

it('CubicBezierCurve3 <-> THREE.CubicBezierCurve3', () => {
  const a: THREE.CubicBezierCurve3 = new CubicBezierCurve3();
  const b: CubicBezierCurve3 = new THREE.CubicBezierCurve3();
  expect([a, b]).toHaveLength(2);
});

it('EllipseCurve <-> THREE.EllipseCurve', () => {
  const a: THREE.EllipseCurve = new EllipseCurve();
  const b: EllipseCurve = new THREE.EllipseCurve();
  expect([a, b]).toHaveLength(2);
});

it('LineCurve <-> THREE.LineCurve', () => {
  const a: THREE.LineCurve = new LineCurve();
  const b: LineCurve = new THREE.LineCurve();
  expect([a, b]).toHaveLength(2);
});

it('LineCurve3 <-> THREE.LineCurve3', () => {
  const a: THREE.LineCurve3 = new LineCurve3();
  const b: LineCurve3 = new THREE.LineCurve3();
  expect([a, b]).toHaveLength(2);
});

it('QuadraticBezierCurve <-> THREE.QuadraticBezierCurve', () => {
  const a: THREE.QuadraticBezierCurve = new QuadraticBezierCurve();
  const b: QuadraticBezierCurve = new THREE.QuadraticBezierCurve();
  expect([a, b]).toHaveLength(2);
});

it('QuadraticBezierCurve3 <-> THREE.QuadraticBezierCurve3', () => {
  const a: THREE.QuadraticBezierCurve3 = new QuadraticBezierCurve3();
  const b: QuadraticBezierCurve3 = new THREE.QuadraticBezierCurve3();
  expect([a, b]).toHaveLength(2);
});

it('SplineCurve <-> THREE.SplineCurve', () => {
  const a: THREE.SplineCurve = new SplineCurve();
  const b: SplineCurve = new THREE.SplineCurve();
  expect([a, b]).toHaveLength(2);
});

it('CurveType matches THREE.CurveType', () => {
  const a: THREE.CurveType = 'centripetal' satisfies CurveType;
  const b: CurveType = 'chordal' satisfies THREE.CurveType;
  expect([a, b]).toHaveLength(2);
});

it('Curves exports every curve class', () => {
  expect(Object.keys(Curves).sort()).toEqual(Object.keys(THREE).filter((k) => /Curve3?$/.test(k) && k !== 'Curve').sort());
});
