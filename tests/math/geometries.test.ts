// Differential tests for the built-in geometries (src/geometries) vs three@0.187.0: generated buffers (typed-array classes,
// lengths, values by Object.is), groups, parameters, bounds, copy/clone and toJSON/fromJSON round trips for random parameters.
import { describe, expect, it } from 'vitest';
import { differential, EXTRA, firstDiff, ownKeys, REAL, LOCUS, Rng, build, snap, surface } from './diff-harness.ts';
import type { Lib } from './diff-harness.ts';
import { GEOMETRY_CLASSES, shapesByUuid } from './geometries-fixtures.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface

const BASE_METHODS = {
  clone: '', toJSON: '', computeBoundingBox: '', computeBoundingSphere: '', computeVertexNormals: '', toNonIndexed: '', translate: 'n n n', applyMatrix4: 'm4',
};
/** BufferGeometry's own accessor-backed fields (Locus-only, see BufferGeometry.ts): values and key order are three's, the descriptor shape is not. */
const GEOMETRY_ACCESSORS = ['index', 'attributes', 'groups'];
/** Runs `fn` with Math.random replaced by a deterministic sequence (default shapes draw a uuid). */
const seeded = <T>(seed: number, fn: () => T): T => {
  const orig = Math.random;
  const r = new Rng(seed);
  Math.random = () => r.next();
  try { return fn(); } finally { Math.random = orig; }
};
const lib = (l: Lib, cls: string): Any => (l as unknown as Record<string, unknown>)[cls];

describe.each(GEOMETRY_CLASSES)('%s differential', (cls) => {
  surface(cls, false); // instance JSON embeds a random uuid
  ownKeys(cls, [], GEOMETRY_ACCESSORS);
  differential({
    name: cls, covers: cls, init: `g.${cls}`, iterations: 25, chains: 12,
    methods: { ...BASE_METHODS, copy: `g.${cls}` },
  });
});

/** The typed-array classes and lengths behind a geometry: what `snap` (plain arrays) cannot tell apart. */
const arrayClasses = (g: Any): unknown => ({
  index: g.index && [g.index.array.constructor.name, g.index.array.length],
  attributes: Object.fromEntries(Object.entries(g.attributes as Record<string, Any>).map(([k, a]) => [k, [a.array.constructor.name, a.array.length, a.itemSize, a.normalized]])),
});
const bounds = (g: Any): unknown => {
  g.computeBoundingBox();
  g.computeBoundingSphere();
  return snap({ box: g.boundingBox, sphere: g.boundingSphere });
};

const SPEC = (cls: string, seed: number) => ({ k: 'make' as const, cls: `${cls}D`, d: [] as number[], seed });

describe('geometry construction matches three bit-for-bit', () => {
  for (const cls of GEOMETRY_CLASSES) {
    it(`${cls}: default and random parameters (buffers, array classes, groups, parameters, bounds)`, () => {
      const warn = console.warn;
      console.warn = () => {};
      try {
        const defaults = [new (lib(REAL, cls))(), new (lib(LOCUS, cls))()] as Any[];
        for (const g of defaults) g.uuid = 'uuid-geo';
        expect(firstDiff(snap(defaults[1]), snap(defaults[0]))).toBeUndefined();
        expect(firstDiff(arrayClasses(defaults[1]), arrayClasses(defaults[0]))).toBeUndefined();
        expect(firstDiff(bounds(defaults[1]), bounds(defaults[0]))).toBeUndefined();
        for (let seed = 1; seed <= 40; seed++) {
          const spec = { ...SPEC(cls, seed), d: EXTRA[`${cls}D`]!(new Rng(seed)) };
          const a = seeded(seed, () => build(REAL, spec)) as Any;
          const b = seeded(seed, () => build(LOCUS, spec)) as Any;
          const ctx = `${cls} seed=${seed} d=${JSON.stringify(spec.d)}`;
          expect(firstDiff(snap(b), snap(a)), ctx).toBeUndefined();
          expect(firstDiff(arrayClasses(b), arrayClasses(a)), ctx).toBeUndefined();
          expect(firstDiff(bounds(b), bounds(a)), ctx).toBeUndefined();
          expect(b.type).toBe(a.type);
          expect(Object.getPrototypeOf(b).constructor.name).toBe(cls);
        }
      } finally { console.warn = warn; }
    });

    it(`${cls}: toJSON and fromJSON round trip`, () => {
      const warn = console.warn;
      console.warn = () => {};
      try {
        for (let seed = 1; seed <= 25; seed++) {
          const spec = { ...SPEC(cls, seed), d: EXTRA[`${cls}D`]!(new Rng(1000 + seed)) };
          const a = seeded(seed, () => build(REAL, spec)) as Any;
          const b = seeded(seed, () => build(LOCUS, spec)) as Any;
          const ctx = `${cls} seed=${seed} d=${JSON.stringify(spec.d)}`;
          const ja = a.toJSON();
          const jb = b.toJSON();
          expect(firstDiff(snap(jb), snap(ja)), ctx).toBeUndefined();
          expect(JSON.stringify(jb), ctx).toBe(JSON.stringify(ja));
          const fromJSON = lib(REAL, cls).fromJSON;
          expect(typeof lib(LOCUS, cls).fromJSON, ctx).toBe(typeof fromJSON);
          if (typeof fromJSON !== 'function') continue;
          // three's loaders hand fromJSON parsed JSON (and, for shape geometries, the shapes by uuid); each library gets its own copy
          const parsed = () => JSON.parse(JSON.stringify(ja));
          const args = (g: Any) => (fromJSON.length === 2 ? [parsed(), shapesByUuid(g)] : [parsed()]);
          const attempt = (l: Lib, g: Any) => { try { return lib(l, cls).fromJSON(...args(g)); } catch (e) { return `${(e as Error).name}: ${(e as Error).message}`; } };
          const ra = attempt(REAL, a); // a serialized UVGenerator is no generator: three throws, and so must we, with the same message
          const rb = attempt(LOCUS, b);
          if (typeof ra === 'string' || typeof rb === 'string') { expect(rb, ctx).toBe(ra); continue; }
          ra.uuid = rb.uuid = 'uuid-geo';
          expect(firstDiff(snap(rb), snap(ra)), ctx).toBeUndefined();
          expect(firstDiff(arrayClasses(rb), arrayClasses(ra)), ctx).toBeUndefined();
        }
      } finally { console.warn = warn; }
    });
  }
});

describe('geometry copy and clone', () => {
  it('copy keeps parameters independent of the source, and clone builds an equal geometry of the same class', () => {
    for (const cls of GEOMETRY_CLASSES) {
      for (const l of [REAL, LOCUS]) {
        const g = new (lib(l, cls))();
        const c = g.clone();
        expect(c.constructor, cls).toBe(g.constructor);
        expect(c.uuid).not.toBe(g.uuid);
        expect(firstDiff(snap(c.parameters), snap(g.parameters)), cls).toBeUndefined();
        if (g.parameters && c.parameters) expect(c.parameters, cls).not.toBe(g.parameters);
      }
    }
  });
});

describe('built-in geometry exports', () => {
  it('every geometry class three exports (Geometries.js) exists with the same name, static fromJSON presence and arity', () => {
    const exported = Object.keys(REAL).filter((k) => /Geometry$/.test(k) && !/Buffer/.test(k) && typeof (REAL as Any)[k] === 'function');
    expect([...GEOMETRY_CLASSES].sort()).toEqual(exported.sort());
    for (const name of GEOMETRY_CLASSES) {
      const T = lib(REAL, name);
      const L = lib(LOCUS, name);
      expect(L.name).toBe(T.name);
      expect(Object.getPrototypeOf(L.prototype).constructor.name, name).toBe(Object.getPrototypeOf(T.prototype).constructor.name);
      expect(L.fromJSON?.length, name).toBe(T.fromJSON?.length);
    }
  });
});

describe('EdgesGeometry thresholds', () => {
  it('every threshold angle (the boundaries included) on coplanar, right-angled and curved sources matches three', () => {
    const sources: [string, unknown[]][] = [['PlaneGeometry', [2, 2, 2, 2]], ['BoxGeometry', [1, 1, 1, 2, 2, 2]], ['SphereGeometry', [1, 8, 6]], ['TorusGeometry', [1, 0.4, 6, 8]]];
    for (const [cls, args] of sources) {
      for (const threshold of [undefined, 0, 1, 15, 30, 45, 89, 90, 91, 179, 180, -1, 1e-9]) {
        const make = (l: Lib) => new (lib(l, 'EdgesGeometry'))(new (lib(l, cls))(...args), threshold);
        const a = make(REAL);
        const b = make(LOCUS);
        for (const g of [a, b]) { g.uuid = 'u'; g.parameters.geometry.uuid = 'u'; }
        expect(firstDiff(snap(b), snap(a)), `${cls} ${threshold}`).toBeUndefined();
        expect(firstDiff(arrayClasses(b), arrayClasses(a)), `${cls} ${threshold}`).toBeUndefined();
      }
    }
  });
});

describe('geometry constructors that throw', () => {
  it('throw the same error as three for parameters three cannot handle', () => {
    const cases: [string, unknown[]][] = [
      ['LatheGeometry', [[new REAL.Vector2(1, 1)]]], ['TubeGeometry', [undefined, 0]], ['TubeGeometry', [undefined, -1]],
      ['PolyhedronGeometry', [[0, 0, 0, 1, 1, 1], [0, 1, 2], 1, -1]], ['TetrahedronGeometry', [1, -1]], ['WireframeGeometry', [{}]],
    ];
    const outcome = (l: Lib, cls: string, args: unknown[]) => {
      const fix = (x: unknown): unknown => (Array.isArray(x) ? x.map(fix) : x instanceof (REAL.Vector2 as Any) ? new (l.Vector2 as Any)((x as Any).x, (x as Any).y) : x);
      try { return snap(new (lib(l, cls))(...(args.map(fix) as unknown[]))); } catch (e) { return `${(e as Error).name}: ${(e as Error).message}`; }
    };
    for (const [cls, args] of cases) expect(outcome(LOCUS, cls, args), `${cls} ${JSON.stringify(args)}`).toEqual(outcome(REAL, cls, args));
  });
});
