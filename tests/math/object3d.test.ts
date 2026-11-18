// Differential tests for Object3D, Group and Scene vs three@0.187.0: every prototype member and the matrix/flag
// properties, on small detached trees. Deferred render updates and engine binding are covered by the randomized
// scene-graph tests (tests/runtime/unit/scene-graph.test.ts, `pnpm test:runtime`).
import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { Object3D } from '../../js/src/core/Object3D.ts';
import { differential, surface } from './diff-harness.ts';
import { OBJECT3D_METHODS } from './object3d-methods.ts';

describe('Object3D differential', () => {
  surface('Object3D', false); // instance JSON embeds a random uuid
  differential({ name: 'Object3D', covers: 'Object3D', init: 'o3t', methods: OBJECT3D_METHODS, iterations: 200, chains: 100 });
});

describe('Group differential', () => {
  surface('Group', false);
  differential({ name: 'Group', covers: 'Group', init: 'o3g', methods: OBJECT3D_METHODS, iterations: 60, chains: 40 });
});

describe('Scene differential', () => {
  surface('Scene', false);
  differential({ name: 'Scene', covers: 'Scene', init: 'o3s', methods: { ...OBJECT3D_METHODS, copy: 'o3s | o3s bool' }, iterations: 60, chains: 40 });
});

// Object-owned position/quaternion/scale are accessor facades over engine storage (tests/compat/deviations.md): every
// observable that only reads own enumerable keys must still equal three's, before and after writes.
describe('Object3D transform facades observe like three', () => {
  const pair = () => {
    const theirs = new THREE.Object3D();
    const mine = new Object3D();
    for (const o of [theirs, mine] as const) {
      o.position.set(1.5, -2, 3);
      o.quaternion.set(0, 0.6, 0, 0.8);
      o.scale.x = 4;
    }
    return [theirs, mine] as const;
  };
  const views: Record<string, (v: object) => unknown> = {
    keys: (v) => Object.keys(v),
    entries: (v) => Object.entries(v).filter(([, x]) => typeof x !== 'function'),
    forIn: (v) => { const ks: string[] = []; for (const k in v) ks.push(k); return ks; },
    json: (v) => JSON.stringify(v),
    spread: (v) => JSON.stringify({ ...v }),
    assign: (v) => JSON.stringify(Object.assign({}, v)),
    hasOwn: (v) => ['x', 'y', 'z', '_x', '_w', 'isQuaternion'].map((k) => Object.hasOwn(v, k)),
    descriptors: (v) => Object.keys(v).map((k) => [k, Object.getOwnPropertyDescriptor(v, k)!.enumerable, Object.getOwnPropertyDescriptor(v, k)!.configurable]),
    structuredClone: (v) => { try { return JSON.stringify(structuredClone(v)); } catch (e) { return (e as Error).name; } },
  };
  for (const member of ['position', 'quaternion', 'scale'] as const) {
    for (const [name, view] of Object.entries(views)) {
      it(`${member}: ${name}`, () => {
        const [theirs, mine] = pair();
        expect(view(mine[member])).toEqual(view(theirs[member]));
        expect(view(new Object3D()[member])).toEqual(view(new THREE.Object3D()[member]));
      });
    }
  }
  it('own keys and JSON of the object itself', () => {
    const [theirs, mine] = pair();
    expect(Object.keys(mine)).toEqual(Object.keys(theirs));
    const strip = (o: object) => JSON.stringify(o, (k, v) => (k === 'uuid' ? '' : v));
    expect(strip(mine)).toBe(strip(theirs));
  });
});
