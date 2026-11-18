// Type-level test (checked by `pnpm typecheck`): each math class and @types/three's declaration are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { Color } from './Color.ts';
import { ColorManagement } from './ColorManagement.ts';
import { Euler } from './Euler.ts';
import { MathUtils } from './MathUtils.ts';
import { Matrix2 } from './Matrix2.ts';
import { Matrix3 } from './Matrix3.ts';
import { Matrix4 } from './Matrix4.ts';
import { Quaternion } from './Quaternion.ts';
import { Box2 } from './Box2.ts';
import { Box3 } from './Box3.ts';
import { Cylindrical } from './Cylindrical.ts';
import { Frustum } from './Frustum.ts';
import { FrustumArray } from './FrustumArray.ts';
import { Interpolant } from './Interpolant.ts';
import { BezierInterpolant } from './interpolants/BezierInterpolant.ts';
import { CubicInterpolant } from './interpolants/CubicInterpolant.ts';
import type { CubicInterpolantSettings } from './interpolants/CubicInterpolant.ts';
import { DiscreteInterpolant } from './interpolants/DiscreteInterpolant.ts';
import { LinearInterpolant } from './interpolants/LinearInterpolant.ts';
import { QuaternionLinearInterpolant } from './interpolants/QuaternionLinearInterpolant.ts';
import { Line3 } from './Line3.ts';
import { Plane } from './Plane.ts';
import { Ray } from './Ray.ts';
import { Sphere } from './Sphere.ts';
import { Spherical } from './Spherical.ts';
import { SphericalHarmonics3 } from './SphericalHarmonics3.ts';
import { Triangle } from './Triangle.ts';
import { Vector2 } from './Vector2.ts';
import { Vector3 } from './Vector3.ts';
import { Vector4 } from './Vector4.ts';
import type { EulerOrder, EulerTuple } from './Euler.ts';
import type { Matrix4Tuple } from './Matrix4.ts';
import type { Vector3Like, Vector3Tuple } from './Vector3.ts';
import type { QuaternionLike } from './Quaternion.ts';
import type { ColorRepresentation, HSL, RGB } from './Color.ts';

it('Vector2 <-> THREE.Vector2', () => {
  const a: THREE.Vector2 = new Vector2();
  const b: Vector2 = new THREE.Vector2();
  expect([a, b]).toHaveLength(2);
});

it('Vector3 <-> THREE.Vector3', () => {
  const a: THREE.Vector3 = new Vector3();
  const b: Vector3 = new THREE.Vector3();
  const like: Vector3Like = new THREE.Vector3();
  const tuple: Vector3Tuple = new Vector3().toArray([0, 0, 0] as Vector3Tuple);
  expect([a, b, like, tuple]).toHaveLength(4);
});

it('Vector4 <-> THREE.Vector4', () => {
  const a: THREE.Vector4 = new Vector4();
  // @types/three omits Vector4.clampLength (present in three's JS), so the reverse direction cannot hold for that member.
  // @ts-expect-error clampLength is missing from @types/three's Vector4
  const b: Vector4 = new THREE.Vector4();
  expect([a, b]).toHaveLength(2);
});

it('Matrix2 <-> THREE.Matrix2', () => {
  const a: THREE.Matrix2 = new Matrix2();
  const b: Matrix2 = new THREE.Matrix2();
  expect([a, b]).toHaveLength(2);
});

it('Matrix3 <-> THREE.Matrix3', () => {
  const a: THREE.Matrix3 = new Matrix3();
  const b: Matrix3 = new THREE.Matrix3();
  expect([a, b]).toHaveLength(2);
});

it('Matrix4 <-> THREE.Matrix4', () => {
  const a: THREE.Matrix4 = new Matrix4();
  const b: Matrix4 = new THREE.Matrix4();
  const tuple: Matrix4Tuple = new Matrix4().toArray();
  expect([a, b, tuple]).toHaveLength(3);
});

it('Quaternion <-> THREE.Quaternion', () => {
  const a: THREE.Quaternion = new Quaternion();
  // @types/three hides Quaternion._x/_y/_z/_w, which three's JS declares and which our class declares too (Matrix4, Vector3
  // and Euler read them across classes), so the reverse direction cannot hold for exactly those four members.
  // @ts-expect-error _x, _y, _z, _w are missing from @types/three's Quaternion
  const b: Quaternion = new THREE.Quaternion();
  const like: QuaternionLike = new THREE.Quaternion();
  expect([a, b, like]).toHaveLength(3);
});

it('Euler <-> THREE.Euler', () => {
  const a: THREE.Euler = new Euler();
  // Same for Euler._x/_y/_z/_order: present in three's JS (and in ours), absent from @types/three.
  // @ts-expect-error _x, _y, _z, _order are missing from @types/three's Euler
  const b: Euler = new THREE.Euler();
  const order: EulerOrder = new THREE.Euler().order;
  const tuple: EulerTuple = new Euler().toArray();
  expect([a, b, order, tuple]).toHaveLength(4);
});

it('Color <-> THREE.Color', () => {
  const a: THREE.Color = new Color();
  const b: Color = new THREE.Color();
  const rep: ColorRepresentation = new THREE.Color();
  const hsl: HSL = new Color().getHSL({ h: 0, s: 0, l: 0 });
  const rgb: RGB = new Color().getRGB({ r: 0, g: 0, b: 0 });
  expect([a, b, rep, hsl, rgb]).toHaveLength(5);
});

it('Box2 <-> THREE.Box2', () => {
  const a: THREE.Box2 = new Box2();
  const b: Box2 = new THREE.Box2();
  expect([a, b]).toHaveLength(2);
});

it('Box3 <-> THREE.Box3, and Box3 accepts real three objects where it reads only a structural shape', () => {
  const a: THREE.Box3 = new Box3();
  const b: Box3 = new THREE.Box3();
  const mesh = new THREE.Mesh(new THREE.BoxGeometry());
  const instanced = new THREE.InstancedMesh(new THREE.BoxGeometry(), undefined, 1);
  const batched = new THREE.BatchedMesh(1, 1, 1);
  const group = new THREE.Group();
  const fromObjects = [a.setFromObject(mesh), new Box3().setFromObject(mesh), new Box3().expandByObject(instanced),
    new Box3().setFromObject(batched, true), new Box3().setFromObject(group), new Box3().setFromBufferAttribute(new THREE.BufferAttribute(new Float32Array(3), 3)),
    new Box3().setFromBufferAttribute(new THREE.InterleavedBufferAttribute(new THREE.InterleavedBuffer(new Float32Array(3), 3), 3, 0))];
  expect([b, fromObjects]).toHaveLength(2);
});

it('Sphere <-> THREE.Sphere', () => {
  const a: THREE.Sphere = new Sphere();
  const b: Sphere = new THREE.Sphere();
  expect([a, b]).toHaveLength(2);
});

it('Plane <-> THREE.Plane', () => {
  const a: THREE.Plane = new Plane();
  const b: Plane = new THREE.Plane();
  expect([a, b]).toHaveLength(2);
});

it('Ray <-> THREE.Ray', () => {
  const a: THREE.Ray = new Ray();
  const b: Ray = new THREE.Ray();
  expect([a, b]).toHaveLength(2);
});

it('Line3 <-> THREE.Line3', () => {
  const a: THREE.Line3 = new Line3();
  const b: Line3 = new THREE.Line3();
  expect([a, b]).toHaveLength(2);
});

it('Triangle <-> THREE.Triangle (overloaded getInterpolation / getInterpolatedAttribute included)', () => {
  const a: THREE.Triangle = new Triangle();
  // Same cause as Vector4: getInterpolation's Vector4 overload takes our Vector4, which @types/three's Vector4 is not assignable to (clampLength).
  // @ts-expect-error THREE.Triangle's Vector4 overloads need @types/three's Vector4, which is not assignable to ours
  const b: Triangle = new THREE.Triangle();
  const v = new THREE.Vector3();
  const w = new Vector4();
  const results = [Triangle.getInterpolation(v, v, v, v, v, v, v, v), Triangle.getInterpolation(v, v, v, v, w, w, w, w),
    Triangle.getInterpolatedAttribute(new THREE.BufferAttribute(new Float32Array(9), 3), 0, 1, 2, v, v)];
  expect([a, b, results]).toHaveLength(3);
});

it('Frustum <-> THREE.Frustum and FrustumArray <-> THREE.FrustumArray, with real objects, sprites and cameras', () => {
  const a: THREE.Frustum = new Frustum();
  const b: Frustum = new THREE.Frustum();
  const c: THREE.FrustumArray = new FrustumArray();
  // @types/three does not declare FrustumArray._frustums/_count, which three's JS and ours both have.
  // @ts-expect-error _frustums and _count are missing from @types/three's FrustumArray
  const d: FrustumArray = new THREE.FrustumArray();
  const hits = [new Frustum().intersectsObject(new THREE.Mesh()), new Frustum().intersectsObject(new THREE.InstancedMesh(new THREE.BufferGeometry(), undefined, 1)),
    new Frustum().intersectsSprite(new THREE.Sprite()), new FrustumArray().setFromArrayCamera(new THREE.ArrayCamera()), new FrustumArray().intersectsObject(new THREE.Mesh()),
    new FrustumArray().intersectsSprite(new THREE.Sprite())];
  expect([a, b, c, d, hits]).toHaveLength(5);
});

it('Spherical, Cylindrical <-> THREE', () => {
  const a: THREE.Spherical = new Spherical();
  const b: Spherical = new THREE.Spherical();
  const c: THREE.Cylindrical = new Cylindrical();
  const d: Cylindrical = new THREE.Cylindrical();
  expect([a, b, c, d]).toHaveLength(4);
});

it('SphericalHarmonics3 <-> THREE.SphericalHarmonics3', () => {
  const a: THREE.SphericalHarmonics3 = new SphericalHarmonics3();
  const b: SphericalHarmonics3 = new THREE.SphericalHarmonics3();
  expect([a, b]).toHaveLength(2);
});

it('Interpolant classes <-> THREE', () => {
  const pp = new Float32Array(2);
  const a: THREE.Interpolant = new Interpolant(pp, pp, 1);
  // three's JS keeps the interval-search cache in _cachedIndex, which @types/three does not declare.
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant
  const b: Interpolant = new THREE.LinearInterpolant(pp, pp, 1);
  const settings: CubicInterpolantSettings = new THREE.CubicInterpolant(pp, pp, 1).DefaultSettings_;
  const others = [new LinearInterpolant(pp, pp, 1) satisfies THREE.LinearInterpolant, new DiscreteInterpolant(pp, pp, 1) satisfies THREE.DiscreteInterpolant,
    new QuaternionLinearInterpolant(pp, pp, 4) satisfies THREE.QuaternionLinearInterpolant, new CubicInterpolant(pp, pp, 1) satisfies THREE.CubicInterpolant,
    new BezierInterpolant(pp, pp, 1) satisfies THREE.BezierInterpolant];
  expect([a, b, settings, others]).toHaveLength(4);
});

it('ColorManagement and MathUtils are assignable to their @types/three declarations', () => {
  const cm: typeof THREE.ColorManagement = ColorManagement;
  const mu: typeof THREE.MathUtils = MathUtils;
  expect([cm, mu]).toHaveLength(2);
});

it('constructor sides (statics and construct signatures) are assignable to @types/three', () => {
  const ctors = [
    Vector2 satisfies typeof THREE.Vector2, Vector3 satisfies typeof THREE.Vector3, Vector4 satisfies typeof THREE.Vector4,
    Matrix2 satisfies typeof THREE.Matrix2, Matrix3 satisfies typeof THREE.Matrix3, Matrix4 satisfies typeof THREE.Matrix4,
    Quaternion satisfies typeof THREE.Quaternion, Euler satisfies typeof THREE.Euler, Color satisfies typeof THREE.Color,
    Box2 satisfies typeof THREE.Box2, Box3 satisfies typeof THREE.Box3, Sphere satisfies typeof THREE.Sphere, Plane satisfies typeof THREE.Plane,
    Ray satisfies typeof THREE.Ray, Line3 satisfies typeof THREE.Line3, Triangle satisfies typeof THREE.Triangle, Frustum satisfies typeof THREE.Frustum,
    FrustumArray satisfies typeof THREE.FrustumArray, Spherical satisfies typeof THREE.Spherical, Cylindrical satisfies typeof THREE.Cylindrical,
    SphericalHarmonics3 satisfies typeof THREE.SphericalHarmonics3, Interpolant satisfies typeof THREE.Interpolant,
    LinearInterpolant satisfies typeof THREE.LinearInterpolant, DiscreteInterpolant satisfies typeof THREE.DiscreteInterpolant,
    CubicInterpolant satisfies typeof THREE.CubicInterpolant, QuaternionLinearInterpolant satisfies typeof THREE.QuaternionLinearInterpolant,
    BezierInterpolant satisfies typeof THREE.BezierInterpolant,
  ];
  expect(ctors).toHaveLength(27);
});
