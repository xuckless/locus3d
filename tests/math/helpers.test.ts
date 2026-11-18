// Differential tests for the helpers vs three@0.187.0: each helper is built for identically configured targets (lights, cameras,
// boxes, planes, skeletons, meshes, placed in random hierarchies), then driven through sequences of target changes, update(),
// setColors, copy/clone/dispose and world-matrix updates; every generated attribute array, material property, child, matrix and
// own key is compared with Object.is. A second part checks the two deferred-render hooks of core/update-hooks.ts against three's
// updateMatrixWorld overrides.
import { describe, expect, it } from 'vitest';
import { REAL, LOCUS, Rng, build, differential, firstDiff, surface, withSeededRandom } from './diff-harness.ts';
import type { Lib, Spec } from './diff-harness.ts';
import { KINDS } from './diff-harness.ts';
import './camera-light-fixtures.ts';
import './object-fixtures.ts';
import { Box3 } from '../../js/src/math/Box3.ts';
import { Vector3 } from '../../js/src/math/Vector3.ts';
import { Scene } from '../../js/src/scenes/Scene.ts';
import { Box3Helper } from '../../js/src/helpers/Box3Helper.ts';
import { HELPER_CLASSES } from './helper-fixtures.ts';
import { runUpdateHooksUnder } from '../../js/src/core/update-hooks.ts';

const refreshHelpersBeforeUpdate = (root: unknown) => runUpdateHooksUnder(root, 'before');
const refreshHelpersAfterUpdate = (root: unknown) => runUpdateHooksUnder(root, 'after');
import { OBJECT3D_DESCRIPTOR_DEVIATIONS, OBJECT3D_METHODS } from './object3d-methods.ts';

// The inherited Object3D members are differential-tested on Object3D itself (object3d.test.ts); a representative subset runs on
// each helper, enough to catch a helper interfering with structure, matrices, cloning or serialisation.
const INHERITED = ['add', 'remove', 'clone', 'toJSON', 'applyMatrix4', 'updateWorldMatrix', 'dispose', '=matrixAutoUpdate'];
const BASE: Record<string, string> = Object.fromEntries(INHERITED.map((k) => [k, OBJECT3D_METHODS[k]!]));
const ON_PARENT = { 'parent.updateMatrixWorld': 'bool | ', 'parent.position.set': 'hp.n hp.n hp.n', 'parent.rotation.set': 'hp.n hp.n hp.n' };
const OWN = { updateMatrixWorld: 'bool | ', 'position.set': 'hp.n hp.n hp.n', 'scale.set': 'hp.n hp.n hp.n', ...ON_PARENT };
const LINES = { raycast: 'rc ints' };

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface

/** Own keys, order and descriptors of a fresh helper built from the same random data by both libraries. */
const MESH_DESCRIPTOR_DEVIATIONS = [...OBJECT3D_DESCRIPTOR_DEVIATIONS, 'geometry', 'material', 'renderOrder', 'frustumCulled', 'layers'];
const sameOwnKeys = (cls: string, exempt: readonly string[] = OBJECT3D_DESCRIPTOR_DEVIATIONS) => {
  it(`${cls} fresh instance own keys, order and descriptors equal three's`, () => {
    for (let seed = 1; seed <= 12; seed++) {
      const spec = KINDS[`hp.${cls}`]!(new Rng(seed));
      // seeded, so the uuids of the geometries three shares between instances (ArrowHelper) are equal on both sides
      const theirs = withSeededRandom(seed, () => build(REAL, spec)) as object;
      const mine = withSeededRandom(seed, () => build(LOCUS, spec)) as object;
      expect(Object.keys(mine), `seed ${seed}`).toEqual(Object.keys(theirs));
      for (const k of Object.keys(theirs)) {
        if (exempt.includes(k)) continue;
        const a = Object.getOwnPropertyDescriptor(theirs, k)!;
        const b = Object.getOwnPropertyDescriptor(mine, k)!;
        expect({ k, accessor: !!b.get, enumerable: b.enumerable, configurable: b.configurable, writable: b.writable }, k).toEqual({ k, accessor: !!a.get, enumerable: a.enumerable, configurable: a.configurable, writable: a.writable });
      }
    }
  });
};

const subject = (cls: string, methods: Record<string, string>, iterations = 14, chains = 14, exempt?: readonly string[]) => {
  describe(`${cls} differential`, () => {
    surface(cls, false);
    sameOwnKeys(cls, exempt);
    differential({ name: cls, covers: cls, init: `hp.${cls}`, methods, iterations, chains });
  });
};

subject('ArrowHelper', {
  ...BASE, ...OWN, setDirection: 'hp.dir', setLength: 'hp.len | hp.len hp.len | hp.len hp.len hp.len', setColor: 'hex | str | c',
  copy: 'hp.ArrowHelper', 'line.updateMatrix': '', 'cone.updateMatrix': '', 'cone.position.set': 'hp.n hp.n hp.n',
});
subject('AxesHelper', { ...BASE, ...OWN, ...LINES, setColors: 'hex hex hex | str str str | c c c | hex str c', copy: 'hp.AxesHelper | hp.AxesHelper bool' });
subject('GridHelper', { ...BASE, ...OWN, ...LINES, copy: 'hp.GridHelper | hp.GridHelper bool' });
subject('PolarGridHelper', { ...BASE, ...OWN, ...LINES, copy: 'hp.PolarGridHelper | hp.PolarGridHelper bool' });
subject('BoxHelper', {
  ...BASE, ...OWN, ...LINES, update: '', setFromObject: 'ob.MeshObj | ob.Line | ob.Scene', copy: 'hp.BoxHelper | hp.BoxHelper bool',
  'object.position.set': 'hp.n hp.n hp.n', 'object.scale.set': 'hp.n hp.n hp.n', 'object.rotation.set': 'hp.n hp.n hp.n', 'object.updateMatrixWorld': 'bool | ', '=object': 'ob.MeshObj | nul',
});
subject('Box3Helper', {
  ...BASE, ...OWN, ...LINES, copy: 'hp.Box3Helper | hp.Box3Helper bool', 'box.set': 'v3 v3', 'box.makeEmpty': '', 'box.expandByPoint': 'hp.v', 'box.translate': 'hp.v', '=box': 'b3',
});
subject('PlaneHelper', {
  ...BASE, ...OWN, ...LINES, copy: 'hp.PlaneHelper | hp.PlaneHelper bool', 'plane.set': 'hp.dir hp.n', 'plane.normalize': '', 'plane.negate': '', 'plane.translate': 'hp.v', '=size': 'hp.n', '=plane': 'pl',
});
subject('CameraHelper', {
  ...BASE, ...OWN, ...LINES, update: '', setColors: 'c c c c c', 'camera.updateProjectionMatrix': '', 'camera.setFocalLength': 'focal', 'camera.updateMatrixWorld': 'bool | ',
  'camera.position.set': 'hp.n hp.n hp.n', 'camera.rotation.set': 'hp.n hp.n hp.n', '=camera.coordinateSystem': 'hp.cs', '=camera._reversedDepth': 'bool', '=camera.near': 'dist', '=camera.far': 'dist', '=camera.zoom': 'dist',
  '=camera.left': 'hp.n', '=camera.right': 'hp.n', '=camera.top': 'hp.n', '=camera.bottom': 'hp.n', 'camera.setViewOffset': 'px px px px px px',
}, 20, 14);

const LIGHT = {
  update: '', '=color': 'hp.col', 'light.updateMatrixWorld': 'bool | ', 'light.updateWorldMatrix': 'bool bool', 'light.position.set': 'hp.n hp.n hp.n', 'light.rotation.set': 'hp.n hp.n hp.n',
  'light.color.set': 'hex | str | c', 'light.parent.position.set': 'hp.n hp.n hp.n', 'light.parent.scale.set': 'hp.n hp.n hp.n',
};
const TARGET = { 'light.target.position.set': 'hp.n hp.n hp.n', 'light.target.updateMatrixWorld': 'bool | ', 'light.target.parent.position.set': 'hp.n hp.n hp.n' };
subject('DirectionalLightHelper', { ...BASE, ...OWN, ...LIGHT, ...TARGET }, 14, 14);
subject('HemisphereLightHelper', { ...BASE, ...OWN, ...LIGHT, 'light.groundColor.set': 'hex | str | c', '=material.wireframe': 'bool' }, 14, 14);
subject('PointLightHelper', { ...BASE, ...OWN, ...LIGHT, ...LINES, '=light.distance': 'dist', copy: 'hp.PointLightHelper | hp.PointLightHelper bool', updateMorphTargets: '', '=geometry': 'geo' }, 14, 14, MESH_DESCRIPTOR_DEVIATIONS);
subject('SpotLightHelper', { ...BASE, ...OWN, ...LIGHT, ...TARGET, '=light.angle': 'hp.angle', '=light.distance': 'dist' }, 14, 14);
subject('SkeletonHelper', {
  ...BASE, ...OWN, ...LINES, setColors: 'c c', 'root.updateMatrixWorld': 'bool | ', 'root.position.set': 'hp.n hp.n hp.n', 'root.rotation.set': 'hp.n hp.n hp.n',
  'bones.0.position.set': 'hp.n hp.n hp.n', 'bones.1.rotation.set': 'hp.n hp.n hp.n', 'bones.2.scale.set': 'hp.n hp.n hp.n', 'bones.0.parent.updateMatrixWorld': 'bool | ',
}, 14, 14);

describe('helper fixtures', () => {
  it('cover every helper class', () => {
    expect([...HELPER_CLASSES].sort()).toEqual(Object.keys(REAL).filter((k) => /Helper$/.test(k)).sort());
  });
});

// ---------------------------------------------------------------- deferred-render hooks

/** Everything Box3Helper, PlaneHelper and SkeletonHelper's updateMatrixWorld overrides write (transform inputs and geometry attributes). */
const effects = (helper: Any): unknown => ({
  position: [...[helper.position.x, helper.position.y, helper.position.z]],
  quaternion: [helper.quaternion.x, helper.quaternion.y, helper.quaternion.z, helper.quaternion.w],
  scale: [helper.scale.x, helper.scale.y, helper.scale.z],
  attributes: Object.fromEntries(Object.entries(helper.geometry.attributes as Record<string, { array: ArrayLike<number> }>).map(([k, a]) => [k, Array.from(a.array)])),
  versions: Object.fromEntries(Object.entries(helper.geometry.attributes as Record<string, { version: number }>).map(([k, a]) => [k, a.version])),
});

const topmost = (o: Any): Any => { while (o.parent !== null) o = o.parent; return o; };

/** Changes the target of `helper` the same way on both libraries (the Rng stream is consumed identically). */
const mutate = (lib: Lib, cls: string, helper: Any, r: Rng): void => {
  const V3 = lib.Vector3 as unknown as new (x: number, y: number, z: number) => Any;
  const pt = (): Any => new V3(r.int(-6, 6) + r.next(), r.int(-6, 6) + r.next(), r.int(-6, 6) + r.next());
  if (cls === 'Box3Helper') {
    if (r.chance(0.15)) helper.box.makeEmpty();
    else { const lo = pt(); helper.box.set(lo, new V3(lo.x + r.next() * 4, lo.y + r.next() * 4, lo.z + r.next() * 4)); }
  } else if (cls === 'PlaneHelper') {
    helper.plane.set(new V3(r.next() - 0.5, r.next() - 0.5, r.next() - 0.5).normalize(), r.int(-3, 3));
    helper.size = r.int(1, 5);
  } else {
    helper.root.position.copy(pt());
    helper.root.rotation.set(r.next() * 3, r.next() * 3, r.next() * 3);
    const bone = helper.bones[r.int(0, Math.max(0, helper.bones.length - 1))];
    if (bone !== undefined) bone.position.copy(pt());
  }
  if (helper.parent !== null && r.chance(0.7)) {
    helper.parent.position.copy(pt());
    helper.parent.rotation.set(r.next() * 3, r.next() * 3, r.next() * 3);
  }
};

describe('deferred-render hooks (core/update-hooks.ts) equal three\'s updateMatrixWorld overrides', () => {
  for (const cls of ['Box3Helper', 'PlaneHelper', 'SkeletonHelper']) {
    it(`${cls}: before/after hooks leave the transform and the geometry exactly as the scene update does`, () => {
      let effective = 0;
      for (let seed = 1; seed <= 60; seed++) {
        const spec = KINDS[`hp.${cls}`]!(new Rng(seed));
        const theirs = withSeededRandom(seed, () => build(REAL, spec)) as Any;
        const mine = withSeededRandom(seed, () => build(LOCUS, spec)) as Any;
        const rt = new Rng(seed * 7919), rm = new Rng(seed * 7919);
        for (let step = 0; step < 5; step++) {
          mutate(REAL, cls, theirs, rt);
          mutate(LOCUS, cls, mine, rm);
          // the bones' world matrices are brought up to date first on both sides: three's result depends on whether the scene visits them before the helper
          if (cls === 'SkeletonHelper') { theirs.root.updateWorldMatrix(true, true, true); mine.root.updateWorldMatrix(true, true, true); }
          const before = JSON.stringify(effects(mine));
          topmost(theirs).updateMatrixWorld();
          refreshHelpersBeforeUpdate(topmost(mine));
          refreshHelpersAfterUpdate(topmost(mine));
          expect(firstDiff(effects(mine), effects(theirs)), `seed ${seed} step ${step}`).toBeUndefined();
          if (JSON.stringify(effects(mine)) !== before) effective++;
        }
      }
      expect(effective).toBeGreaterThan(40); // the hooks must actually have changed something
    });
  }

  it('only the helpers below the given root are refreshed', () => {
    const make = () => {
      const box = new Box3(new Vector3(1, 2, 3), new Vector3(5, 6, 9));
      const helper = new Box3Helper(box);
      const scene = new Scene();
      return { helper, scene };
    };
    const a = make(), b = make();
    (a.scene as Any).add(a.helper);
    (b.scene as Any).add(b.helper);
    refreshHelpersBeforeUpdate(a.scene);
    expect(a.helper.scale.x).toBe(2);
    expect(b.helper.scale.x).toBe(1);
  });
});
