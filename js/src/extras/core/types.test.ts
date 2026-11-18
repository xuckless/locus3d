// Type-level test (checked by `pnpm typecheck`): Curve, CurvePath, Path, Shape, ShapePath and @types/three's declarations are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { Curve } from './Curve.ts';
import type { CurveJSON } from './Curve.ts';
import { CurvePath } from './CurvePath.ts';
import type { CurvePathJSON } from './CurvePath.ts';
import { Path } from './Path.ts';
import type { PathJSON } from './Path.ts';
import { Shape } from './Shape.ts';
import type { ShapeJSON } from './Shape.ts';
import { ShapePath } from './ShapePath.ts';
import { LineCurve } from '../curves/LineCurve.ts';
import { LineCurve3 } from '../curves/LineCurve3.ts';
import { Vector2 } from '../../math/Vector2.ts';
import { Vector3 } from '../../math/Vector3.ts';

// Curve is abstract in @types/three; the two concrete line curves stand in for it.
it('Curve <-> THREE.Curve', () => {
  const a: THREE.Curve<THREE.Vector2> = new LineCurve();
  const b: Curve<Vector2> = new THREE.LineCurve();
  const c: THREE.Curve<THREE.Vector3> = new LineCurve3();
  const d: Curve<Vector3> = new THREE.LineCurve3();
  const json: CurveJSON = new THREE.LineCurve().toJSON();
  const theirs: THREE.CurveJSON = new LineCurve().toJSON();
  expect([a, b, c, d, json, theirs]).toHaveLength(6);
});

it('CurvePath <-> THREE.CurvePath', () => {
  const a: THREE.CurvePath<THREE.Vector2> = new CurvePath<Vector2>();
  const b: CurvePath<Vector2> = new THREE.CurvePath<THREE.Vector2>();
  const json: CurvePathJSON = new THREE.CurvePath<THREE.Vector2>().toJSON();
  const theirs: THREE.CurvePathJSON = new CurvePath<Vector2>().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('Path <-> THREE.Path', () => {
  const a: THREE.Path = new Path();
  const b: Path = new THREE.Path();
  const json: PathJSON = new THREE.Path().toJSON();
  const theirs: THREE.PathJSON = new Path().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('Shape <-> THREE.Shape', () => {
  const a: THREE.Shape = new Shape();
  const b: Shape = new THREE.Shape();
  const json: ShapeJSON = new THREE.Shape().toJSON();
  const theirs: THREE.ShapeJSON = new Shape().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('ShapePath <-> THREE.ShapePath', () => {
  const a: THREE.ShapePath = new ShapePath();
  const b: ShapePath = new THREE.ShapePath();
  expect([a, b]).toHaveLength(2);
});
