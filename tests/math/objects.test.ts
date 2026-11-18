// Differential tests for Raycaster and the plain objects (Line family, Points, Sprite, LOD, Bone, ClippingGroup, Skeleton) vs
// three@0.187.0: every prototype member and property on detached objects and inside Group / Scene hierarchies, with random
// geometries (indexed or not, draw ranges, interleaved), transforms, rays, thresholds, layers and cameras.
import { describe, expect, it } from 'vitest';
import { KINDS, differential, ownKeys, REAL, LOCUS, surface, Rng, build } from './diff-harness.ts';
import type { Lib, Spec } from './diff-harness.ts';
import './camera-light-fixtures.ts';
import './object-fixtures.ts';
import { OBJECT3D_DESCRIPTOR_DEVIATIONS, RAYCASTABLE_BASE_METHODS } from './object3d-methods.ts';

const MORPH_PROPS = { '=morphTargetInfluences': 'nums | nul', '=morphTargetDictionary': 'ibdata | nul' };

describe('Line differential', () => {
  surface('Line', false);
  ownKeys('Line', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'Line', covers: 'Line', init: 'ob.Line',
    methods: { ...RAYCASTABLE_BASE_METHODS, ...MORPH_PROPS, copy: 'ob.Line | ob.Line bool', computeLineDistances: '', updateMorphTargets: '', '=geometry': 'geo', '=material': 'mat.LineBasicMaterial' },
    iterations: 120, chains: 30,
  });
});

describe('LineSegments differential', () => {
  surface('LineSegments', false);
  ownKeys('LineSegments', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'LineSegments', covers: 'LineSegments', init: 'ob.LineSegments',
    methods: { ...RAYCASTABLE_BASE_METHODS, ...MORPH_PROPS, copy: 'ob.LineSegments | ob.Line bool', computeLineDistances: '', updateMorphTargets: '', '=geometry': 'geo' },
    iterations: 120, chains: 30,
  });
});

describe('LineLoop differential', () => {
  surface('LineLoop', false);
  ownKeys('LineLoop', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'LineLoop', covers: 'LineLoop', init: 'ob.LineLoop',
    methods: { ...RAYCASTABLE_BASE_METHODS, copy: 'ob.LineLoop | ob.Line bool', computeLineDistances: '', updateMorphTargets: '', '=geometry': 'geo' },
    iterations: 120, chains: 30,
  });
});

describe('Points differential', () => {
  surface('Points', false);
  ownKeys('Points', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'Points', covers: 'Points', init: 'ob.Points',
    methods: { ...RAYCASTABLE_BASE_METHODS, ...MORPH_PROPS, copy: 'ob.Points | ob.Points bool', updateMorphTargets: '', '=geometry': 'geo', '=material': 'mat.PointsMaterial' },
    iterations: 120, chains: 30,
  });
});

describe('Sprite differential', () => {
  surface('Sprite', false);
  ownKeys('Sprite', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'Sprite', covers: 'Sprite', init: 'ob.Sprite',
    methods: { ...RAYCASTABLE_BASE_METHODS, copy: 'ob.Sprite | ob.Sprite bool', '=center': 'v2', '=count': 'n', '=material': 'mat.SpriteMaterial' },
    iterations: 120, chains: 30,
  });
});

describe('LOD differential', () => {
  surface('LOD', false);
  ownKeys('LOD', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'LOD', covers: 'LOD', init: 'ob.LOD',
    methods: {
      ...RAYCASTABLE_BASE_METHODS, copy: 'ob.LOD', addLevel: 'o3c n n | o3c n | o3c', removeLevel: 'n', getCurrentLevel: '', getObjectForDistance: 'n',
      update: 'cm.PerspectiveCamera | cm.OrthographicCamera', '=autoUpdate': 'bool',
    },
    iterations: 100, chains: 25,
  });
});

describe('Bone differential', () => {
  surface('Bone', false);
  ownKeys('Bone', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({ name: 'Bone', covers: 'Bone', init: 'ob.Bone', methods: { ...RAYCASTABLE_BASE_METHODS, copy: 'ob.Bone | ob.Bone bool' }, iterations: 60, chains: 40 });
});

describe('ClippingGroup differential', () => {
  surface('ClippingGroup', false);
  ownKeys('ClippingGroup', [], OBJECT3D_DESCRIPTOR_DEVIATIONS);
  differential({
    name: 'ClippingGroup', covers: 'ClippingGroup', init: 'ob.ClippingGroup',
    methods: { ...RAYCASTABLE_BASE_METHODS, copy: 'ob.ClippingGroup | ob.ClippingGroup bool', '=enabled': 'bool', '=clipIntersection': 'bool', '=clipShadows': 'bool', '=clippingPlanes': 'planes' },
    iterations: 60, chains: 40,
  });
});

describe('raycast fixtures', () => {
  // the differential tests are only worth something if the random rays hit the random objects often enough
  for (const cls of ['Line', 'LineSegments', 'LineLoop', 'Points', 'Sprite', 'LOD']) {
    it(`${cls}: random rays hit random ${cls} objects`, () => {
      let hits = 0;
      const warn = console.warn, error = console.error;
      console.warn = () => {};
      console.error = () => {};
      try {
        for (let seed = 1; seed <= 400; seed++) {
          const r = new Rng(seed);
          const object = build(REAL, KINDS[`ob.${cls}`]!(r)) as { raycast(rc: unknown, out: unknown[]): void };
          const rc = build(REAL, KINDS.rc!(r));
          const out: unknown[] = [];
          try { object.raycast(rc, out); } catch { /* a missing camera makes Sprite.raycast throw, as in three */ }
          hits += out.length;
        }
      } finally { console.warn = warn; console.error = error; }
      expect(hits).toBeGreaterThan(cls === 'LOD' ? 8 : 20);
    });
  }
});

describe('Skeleton differential', () => {
  surface('Skeleton', false);
  ownKeys('Skeleton');
  ownKeys('Skeleton', [[]]);
  differential({
    name: 'Skeleton', covers: 'Skeleton', init: 'ob.Skeleton',
    methods: {
      init: '', calculateInverses: '', pose: '', update: '', clone: '', computeBoneTexture: '', getBoneByName: 'bname', dispose: '',
      fromJSON: 'skjson ob.SkeletonBones', toJSON: '', '=bones': 'bonearr', '=uuid': 'sstr',
    },
    iterations: 100, chains: 25,
  });
});

describe('Raycaster differential', () => {
  surface('Raycaster');
  ownKeys('Raycaster');
  differential({
    name: 'Raycaster', covers: 'Raycaster', init: 'ob.Raycaster',
    methods: {
      set: 'v3 v3', setFromCamera: 'v2 cm.PerspectiveCamera | v2 cm.OrthographicCamera | v2 cm.Camera', setFromXRController: 'cam',
      intersectObject: 'ob.Scene | ob.Scene bool | ob.Scene bool ints', intersectObjects: 'ob.SceneList | ob.SceneList bool | ob.SceneList bool ints',
      '=near': 'n', '=far': 'n', '=camera': 'cm.PerspectiveCamera | cm.OrthographicCamera | nul',
    },
    iterations: 200, chains: 60,
  });

  it(`intersections map to the same objects, in the same order (mixed scenes incl. Mesh and InstancedMesh)`, () => {
    // every intersection field by field with Object.is, and `object` by its position in the scene's traversal order
    let hits = 0;
    const warn = console.warn, error = console.error;
    console.warn = () => {};
    console.error = () => {};
    try {
    for (let seed = 1; seed <= 1500; seed++) {
      const r = new Rng(seed);
      const raySpec = KINDS_RC(r);
      const sceneSpec = KINDS_SCENE(r);
      // aim at the world position of a random object of the (real) scene, from a random side, so most rays hit something
      const probe = build(REAL, sceneSpec) as { traverse(f: (o: unknown) => void): void; updateMatrixWorld(force?: boolean): void };
      probe.updateMatrixWorld(true);
      const objects: { getWorldPosition(target: unknown): { x: number; y: number; z: number } }[] = [];
      probe.traverse((o) => { if ((o as { geometry?: unknown }).geometry !== undefined) objects.push(o as never); });
      if (objects.length === 0) continue;
      const p = objects[r.int(0, objects.length - 1)]!.getWorldPosition(new (REAL.Vector3)());
      const from = [p.x + (r.next() - 0.5) * 12, p.y + (r.next() - 0.5) * 12, p.z + 6 + r.next() * 6];
      const to = [p.x + (r.next() - 0.5) * 0.4, p.y + (r.next() - 0.5) * 0.4, p.z + (r.next() - 0.5) * 0.4];
      const length = Math.hypot(to[0]! - from[0]!, to[1]! - from[1]!, to[2]! - from[2]!);
      const result = (lib: Lib) => {
        const rc = build(lib, raySpec) as { set(o: unknown, d: unknown): void; intersectObject(o: unknown, recursive?: boolean): Record<string, unknown>[] };
        rc.set(new lib.Vector3(...from), new lib.Vector3((to[0]! - from[0]!) / length, (to[1]! - from[1]!) / length, (to[2]! - from[2]!) / length));
        const scene = build(lib, sceneSpec) as { traverse(f: (o: unknown) => void): void };
        const order: unknown[] = [];
        scene.traverse((o) => order.push(o));
        return { list: rc.intersectObject(scene, seed % 3 !== 0), order };
      };
      const a = result(REAL);
      const b = result(LOCUS);
      expect(b.list.length, `seed ${seed}`).toBe(a.list.length);
      hits += a.list.length;
      a.list.forEach((hit, i) => {
        const mine = b.list[i]!;
        expect(Object.keys(mine), `seed ${seed} hit ${i}`).toEqual(Object.keys(hit));
        expect(b.order.indexOf(mine.object), `seed ${seed} hit ${i} object`).toBe(a.order.indexOf(hit.object));
        for (const key of Object.keys(hit)) {
          if (key === 'object') continue;
          expect(deepIs(mine[key], hit[key]), `seed ${seed} hit ${i} ${key}`).toBe(true);
        }
      });
    }
    } finally { console.warn = warn; console.error = error; }
    expect(hits).toBeGreaterThan(100); // the fixtures must actually hit things
  });
});

const KINDS_RC = (r: Rng): Spec => KINDS.ob_raycaster_hit!(r);
const KINDS_SCENE = (r: Rng): Spec => KINDS['ob.Scene']!(r);

/** Object.is on numbers; structural for plain data and math objects (own enumerable fields, recursively). */
function deepIs(a: unknown, b: unknown): boolean {
  if (typeof a === 'number' || typeof b === 'number') return Object.is(a, b);
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return Object.is(a, b);
  const ka = Object.keys(a), kb = Object.keys(b);
  return ka.join() === kb.join() && ka.every((k) => deepIs((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k]));
}
