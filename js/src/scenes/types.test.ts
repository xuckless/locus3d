// Type-level test (checked by `pnpm typecheck`): Fog and FogExp2 and @types/three's declarations are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { Fog } from './Fog.ts';
import type { FogJSON } from './Fog.ts';
import { FogExp2 } from './FogExp2.ts';
import type { FogExp2JSON } from './FogExp2.ts';

it('Fog <-> THREE.Fog', () => {
  const a: THREE.Fog = new Fog(0xffffff);
  const b: Fog = new THREE.Fog(0xffffff);
  const json: FogJSON = a.toJSON();
  const theirs: THREE.FogJSON = new Fog(0).toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});

it('FogExp2 <-> THREE.FogExp2', () => {
  const a: THREE.FogExp2 = new FogExp2(0xffffff);
  const b: FogExp2 = new THREE.FogExp2(0xffffff);
  const json: FogExp2JSON = a.toJSON();
  const theirs: THREE.FogExp2JSON = new FogExp2(0).toJSON();
  expect([a, b, json, theirs]).toHaveLength(4);
});
