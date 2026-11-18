// Type-level test (checked by `pnpm typecheck`): the light and shadow classes are assignable to @types/three's declarations, and the
// reverse where it can hold. The reverse direction of every Object3D subclass is a pinned gap with one cause: @types/three's Euler lacks
// the `_x/_y/_z/_order` fields ours declares (see core/object3d-types.test.ts). The shadows are not Object3Ds, but they hold cameras.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { AmbientLight } from './AmbientLight.ts';
import { DirectionalLight } from './DirectionalLight.ts';
import type { DirectionalLightJSON } from './DirectionalLight.ts';
import { DirectionalLightShadow } from './DirectionalLightShadow.ts';
import { HemisphereLight } from './HemisphereLight.ts';
import type { HemisphereLightJSON } from './HemisphereLight.ts';
import { LightProbe } from './LightProbe.ts';
import type { LightProbeJSON } from './LightProbe.ts';
import { PointLight } from './PointLight.ts';
import type { PointLightJSON } from './PointLight.ts';
import { PointLightShadow } from './PointLightShadow.ts';
import { RectAreaLight } from './RectAreaLight.ts';
import { SpotLight } from './SpotLight.ts';
import type { SpotLightJSON } from './SpotLight.ts';
import { SpotLightShadow } from './SpotLightShadow.ts';
import type { SpotLightShadowJSON } from './SpotLightShadow.ts';
import { LightShadow } from './LightShadow.ts';
import type { LightShadowJSON } from './LightShadow.ts';
import type { Light } from './Light.ts';
import type { LightJSON } from './Light.ts';

it('Light <-> THREE.Light', () => {
  const a: THREE.Light = new AmbientLight();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: Light = new THREE.AmbientLight();
  const json: LightJSON = a.toJSON();
  const theirs: THREE.LightJSON = new AmbientLight().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('AmbientLight <-> THREE.AmbientLight', () => {
  const a: THREE.AmbientLight = new AmbientLight();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: AmbientLight = new THREE.AmbientLight();
  expect([a, b]).toHaveLength(2);
});

it('DirectionalLight <-> THREE.DirectionalLight', () => {
  const a: THREE.DirectionalLight = new DirectionalLight();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: DirectionalLight = new THREE.DirectionalLight();
  const json: DirectionalLightJSON = a.toJSON();
  const theirs: THREE.DirectionalLightJSON = new DirectionalLight().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('HemisphereLight <-> THREE.HemisphereLight', () => {
  const a: THREE.HemisphereLight = new HemisphereLight();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: HemisphereLight = new THREE.HemisphereLight();
  const json: HemisphereLightJSON = a.toJSON();
  const theirs: THREE.HemisphereLightJSON = new HemisphereLight().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('PointLight <-> THREE.PointLight', () => {
  const a: THREE.PointLight = new PointLight();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: PointLight = new THREE.PointLight();
  const json: PointLightJSON = a.toJSON();
  const theirs: THREE.PointLightJSON = new PointLight().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('SpotLight <-> THREE.SpotLight', () => {
  const a: THREE.SpotLight = new SpotLight();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: SpotLight = new THREE.SpotLight();
  const json: SpotLightJSON = a.toJSON();
  const theirs: THREE.SpotLightJSON = new SpotLight().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('RectAreaLight <-> THREE.RectAreaLight', () => {
  const a: THREE.RectAreaLight = new RectAreaLight();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: RectAreaLight = new THREE.RectAreaLight();
  expect([a, b]).toHaveLength(2);
});

it('LightProbe <-> THREE.LightProbe', () => {
  const a: THREE.LightProbe = new LightProbe();
  // @ts-expect-error reverse direction: see the note at the top of the file
  const b: LightProbe = new THREE.LightProbe();
  const json: LightProbeJSON = a.toJSON();
  const theirs: THREE.LightProbeJSON = new LightProbe().toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('light shadows <-> THREE', () => {
  const directional: THREE.DirectionalLightShadow = new DirectionalLightShadow();
  const spot: THREE.SpotLightShadow = new SpotLightShadow();
  const point: THREE.PointLightShadow = new PointLightShadow();
  const base: THREE.LightShadow = directional;
  // @ts-expect-error reverse direction: the shadow cameras are Object3Ds, see the note at the top of the file
  const reverse: DirectionalLightShadow = new THREE.DirectionalLight().shadow;
  const json: LightShadowJSON = base.toJSON();
  const theirs: THREE.LightShadowJSON = new DirectionalLightShadow().toJSON();
  const spotJson: SpotLightShadowJSON = spot.toJSON();
  const spotTheirs: THREE.SpotLightShadowJSON = new SpotLightShadow().toJSON();
  // @ts-expect-error reverse direction: @types/three omits LightShadow's runtime members _frustum, _frameExtents, _viewportCount, _viewports and _updateMatrix
  const generic: LightShadow = point;
  expect([directional, spot, point, base, reverse, json, theirs, spotJson, spotTheirs, generic]).toHaveLength(10);
});
