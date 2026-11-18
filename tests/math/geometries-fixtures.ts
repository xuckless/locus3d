// Fixtures for the built-in geometry differential tests: random constructor arguments (defaults, edge cases, shapes, paths,
// source geometries) described as plain data and built identically by each library.
// Registers the `g.<Class>` argument kinds and their MAKE / EXTRA recipes in the shared harness tables.
import { EXTRA, KINDS, MAKE, REAL, Rng, maker } from './diff-harness.ts';
import type { Lib } from './diff-harness.ts';
import { ctor } from './camera-light-fixtures.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface
/** One constructor-argument description (plain data; `undefined` entries leave the default in place). */
type Desc = Any;

/** Every built-in geometry class, in three's export order. */
export const GEOMETRY_CLASSES = [
  'BoxGeometry', 'CapsuleGeometry', 'CircleGeometry', 'ConeGeometry', 'CylinderGeometry', 'DodecahedronGeometry', 'EdgesGeometry',
  'ExtrudeGeometry', 'IcosahedronGeometry', 'LatheGeometry', 'OctahedronGeometry', 'PlaneGeometry', 'PolyhedronGeometry', 'RingGeometry',
  'ShapeGeometry', 'SphereGeometry', 'TetrahedronGeometry', 'TorusGeometry', 'TorusKnotGeometry', 'TubeGeometry', 'WireframeGeometry',
] as const;

// ---------------------------------------------------------------- argument pools

const pick = <T>(r: Rng, pool: readonly T[]): T => pool[r.int(0, pool.length - 1)]!;
const dim = (r: Rng): number | undefined => pick(r, [undefined, undefined, 1, 2, 0.5, 3.25, 0, -1, -0.5, 1e-3, r.next() * 4]);
const seg = (r: Rng, max = 6): number | undefined => pick(r, [undefined, undefined, 0, 1, 2, 3, 4, 2.5, 0.5, -1, r.int(1, max), r.int(1, max)]);
const ang = (r: Rng): number | undefined => pick(r, [undefined, undefined, 0, Math.PI / 2, Math.PI, Math.PI * 2, 1, 3, -1, 7, 0.3, r.next() * 7 - 1]);
const flag = (r: Rng): boolean | undefined => pick(r, [undefined, true, false]);

// ---------------------------------------------------------------- shapes, paths, source geometries

/** An outline (and holes) as polygon points; `curved` turns every other edge into a quadratic curve. */
const polygon = (r: Rng, n: number, cx: number, cy: number, rad: number, degenerate: number): number[][] => {
  const dir = r.chance(0.5) ? 1 : -1;
  const pts = Array.from({ length: n }, (_, i) => {
    const a = (dir * i * 2 * Math.PI) / n;
    const k = rad * (0.6 + r.next() * 0.4);
    return [cx + k * Math.cos(a), cy + k * Math.sin(a)];
  });
  if (degenerate === 1) pts.splice(1, 0, [...pts[0]!]); // duplicate consecutive point
  if (degenerate === 2) pts.push([...pts[0]!]); // explicitly closed
  if (degenerate === 3) return pts.map((p, i) => [i * 0.5, i * 0.5 + 0 * p[0]!]); // collinear
  if (degenerate === 4) return pts.map((p) => [p[0]! * 1e-12, p[1]! * 1e-12]); // tiny
  return pts;
};
const shapeDesc = (r: Rng): Desc => {
  const degenerate = r.chance(0.7) ? 0 : r.int(1, 4);
  const holes = r.chance(0.5) ? [] : Array.from({ length: r.int(1, 2) }, (_, i) => polygon(r, r.int(3, 5), i * 0.1, 0, 0.3, 0));
  return { outline: polygon(r, r.int(3, 6), 0, 0, 3, degenerate), holes, curved: r.chance(0.3), uuid: r.int(0, 999) };
};
const buildShape = (l: Lib, d: Desc): Any => {
  const V = ctor(l, 'Vector2');
  const shape = new (ctor(l, 'Shape'))();
  const pts: number[][] = d.outline;
  if (d.curved) {
    shape.moveTo(pts[0]![0], pts[0]![1]);
    pts.slice(1).forEach((p, i) => (i % 2 ? shape.quadraticCurveTo(p[0]! + 0.4, p[1]! - 0.3, p[0], p[1]) : shape.lineTo(p[0], p[1])));
  } else shape.setFromPoints(pts.map((p) => new V(p[0], p[1])));
  for (const h of d.holes as number[][][]) shape.holes.push(new (ctor(l, 'Path'))(h.map((p) => new V(p[0], p[1]))));
  shape.uuid = `uuid-shape-${d.uuid}`;
  return shape;
};
/** `shapes` argument: undefined, one shape, or an array of shapes (possibly empty). */
const shapesDesc = (r: Rng): Desc => pick(r, ['none', 'one', 'one', 'many', 'many', 'empty']) === 'none' ? undefined : r.chance(0.5) ? shapeDesc(r) : Array.from({ length: r.int(0, 3) }, () => shapeDesc(r));
const buildShapes = (l: Lib, d: Desc): Any => (d === undefined ? undefined : Array.isArray(d) ? d.map((s) => buildShape(l, s)) : buildShape(l, d));

const pathDesc = (r: Rng): Desc => {
  const pts = Array.from({ length: r.int(2, 5) }, () => [r.int(-3, 3) + r.next(), r.int(-3, 3) + r.next(), r.int(-3, 3) + r.next()]);
  return { kind: r.int(0, 3), pts, closed: r.chance(0.4), curveType: pick(r, [undefined, 'centripetal', 'chordal', 'catmullrom']), tension: pick(r, [undefined, 0, 0.5]) };
};
const buildPath = (l: Lib, d: Desc): Any => {
  if (d === undefined) return undefined;
  const V = ctor(l, 'Vector3');
  const v = (i: number) => new V(...(d.pts[i % d.pts.length] as number[]));
  switch (d.kind) {
    case 0: return new (ctor(l, 'CatmullRomCurve3'))(d.pts.map((p: number[]) => new V(...p)), d.closed, d.curveType, d.tension);
    case 1: return new (ctor(l, 'LineCurve3'))(v(0), v(1));
    case 2: return new (ctor(l, 'QuadraticBezierCurve3'))(v(0), v(1), v(2));
    default: return new (ctor(l, 'CubicBezierCurve3'))(v(0), v(1), v(2), v(3));
  }
};

/** A source geometry for EdgesGeometry / WireframeGeometry: indexed or flat, grouped or not. */
const sourceDesc = (r: Rng): Desc => {
  if (r.chance(0.1)) return undefined;
  return { kind: r.int(0, 7), a: r.int(1, 3), b: r.int(3, 6), flat: r.chance(0.35), groups: pick(r, ['keep', 'keep', 'clear', 'partial']) };
};
const buildSource = (l: Lib, d: Desc): Any => {
  if (d === undefined) return undefined;
  const C = (n: string) => ctor(l, n);
  const g = ((): Any => {
    switch (d.kind) {
      case 0: return new (C('BoxGeometry'))(1, 2, 3, d.a, d.a, 1);
      case 1: return new (C('SphereGeometry'))(1, d.b + 2, d.b);
      case 2: return new (C('CylinderGeometry'))(1, 0.5, 2, d.b, d.a);
      case 3: return new (C('PlaneGeometry'))(2, 1, d.a, d.a);
      case 4: return new (C('TorusGeometry'))(1, 0.4, d.b, d.b + 1);
      case 5: return new (C('OctahedronGeometry'))(1, d.a - 1);
      case 6: return new (C('IcosahedronGeometry'))(2, d.a - 1);
      default: return new (C('CapsuleGeometry'))(1, 1, d.a, d.b);
    }
  })();
  const out = d.flat ? g.toNonIndexed() : g;
  if (d.groups === 'clear') out.clearGroups();
  if (d.groups === 'partial') { out.clearGroups(); out.addGroup(0, 6, 0); }
  out.uuid = 'uuid-source';
  return out;
};

const uvGenerator = (l: Lib): Any => {
  const V = ctor(l, 'Vector2');
  return {
    generateTopUV: (_g: unknown, v: number[], a: number, b: number, c: number) => [a, b, c].map((i) => new V(v[i * 3]! + 1, v[i * 3 + 2]!)),
    generateSideWallUV: (_g: unknown, v: number[], a: number, b: number, c: number, d: number) => [a, b, c, d].map((i) => new V(v[i * 3 + 1]!, v[i * 3 + 2]! * 2)),
  };
};

// ---------------------------------------------------------------- one recipe per class

interface Recipe { gen: (r: Rng) => Desc; make: (l: Lib, d: Desc) => unknown }
const positional = (cls: string, gen: (r: Rng) => unknown[]): Recipe => ({ gen: (r) => gen(r), make: (l, d) => new (ctor(l, cls))(...(d as unknown[])) });
const polyhedron = (cls: string): Recipe => positional(cls, (r) => [dim(r), pick(r, [undefined, 0, 1, 2, 3, 1.5, -1])]);

const RECIPES: Record<string, Recipe> = {
  BoxGeometry: positional('BoxGeometry', (r) => [dim(r), dim(r), dim(r), seg(r, 4), seg(r, 4), seg(r, 4)]),
  CapsuleGeometry: positional('CapsuleGeometry', (r) => [dim(r), dim(r), seg(r, 5), seg(r, 8), seg(r, 3)]),
  CircleGeometry: positional('CircleGeometry', (r) => [dim(r), seg(r, 12), ang(r), ang(r)]),
  ConeGeometry: positional('ConeGeometry', (r) => [dim(r), dim(r), seg(r, 12), seg(r, 3), flag(r), ang(r), ang(r)]),
  CylinderGeometry: positional('CylinderGeometry', (r) => [dim(r), dim(r), dim(r), seg(r, 12), seg(r, 3), flag(r), ang(r), ang(r)]),
  DodecahedronGeometry: polyhedron('DodecahedronGeometry'),
  IcosahedronGeometry: polyhedron('IcosahedronGeometry'),
  OctahedronGeometry: polyhedron('OctahedronGeometry'),
  TetrahedronGeometry: polyhedron('TetrahedronGeometry'),
  PlaneGeometry: positional('PlaneGeometry', (r) => [dim(r), dim(r), seg(r, 5), seg(r, 5)]),
  RingGeometry: positional('RingGeometry', (r) => [dim(r), dim(r), seg(r, 12), seg(r, 4), ang(r), ang(r)]),
  SphereGeometry: positional('SphereGeometry', (r) => [dim(r), seg(r, 12), seg(r, 8), ang(r), ang(r), ang(r), ang(r)]),
  TorusGeometry: positional('TorusGeometry', (r) => [dim(r), dim(r), seg(r, 8), seg(r, 10), ang(r), ang(r), ang(r)]),
  TorusKnotGeometry: positional('TorusKnotGeometry', (r) => [dim(r), dim(r), seg(r, 12), seg(r, 6), pick(r, [undefined, 1, 2, 3, 0, 2.5]), pick(r, [undefined, 1, 3, 5, 0])]),
  PolyhedronGeometry: {
    gen: (r) => {
      if (r.chance(0.15)) return { args: [] };
      const nv = r.int(3, 6);
      return {
        args: [Array.from({ length: nv * 3 }, () => r.chance(0.1) ? 0 : r.int(-3, 3) + r.next()), Array.from({ length: r.int(1, 3) * 3 }, () => r.int(0, nv - 1)), dim(r), pick(r, [undefined, 0, 1, 2])],
      };
    },
    make: (l, d) => new (ctor(l, 'PolyhedronGeometry'))(...(d.args as unknown[])),
  },
  LatheGeometry: {
    gen: (r) => ({
      points: r.chance(0.2) ? undefined : Array.from({ length: r.int(2, 6) }, () => [r.chance(0.15) ? 0 : r.next() * 3, r.int(-3, 3) + r.next()]),
      rest: [seg(r, 8), ang(r), ang(r)],
    }),
    make: (l, d) => new (ctor(l, 'LatheGeometry'))(d.points && d.points.map((p: number[]) => new (ctor(l, 'Vector2'))(p[0], p[1])), ...d.rest),
  },
  TubeGeometry: {
    gen: (r) => ({ path: r.chance(0.2) ? undefined : pathDesc(r), rest: [pick(r, [undefined, 1, 2, 5, 8, 3.5]), dim(r), pick(r, [undefined, 1, 3, 5, 8]), flag(r)] }),
    make: (l, d) => new (ctor(l, 'TubeGeometry'))(buildPath(l, d.path), ...d.rest),
  },
  EdgesGeometry: {
    gen: (r) => ({ src: sourceDesc(r), threshold: pick(r, [undefined, 0, 1, 30, 89, 90, 180, -1, 1e-9]) }),
    make: (l, d) => new (ctor(l, 'EdgesGeometry'))(buildSource(l, d.src), d.threshold),
  },
  WireframeGeometry: {
    gen: (r) => ({ src: sourceDesc(r) }),
    make: (l, d) => new (ctor(l, 'WireframeGeometry'))(buildSource(l, d.src)),
  },
  ShapeGeometry: {
    gen: (r) => ({ shapes: shapesDesc(r), curveSegments: pick(r, [undefined, 1, 3, 6, 0]) }),
    make: (l, d) => new (ctor(l, 'ShapeGeometry'))(buildShapes(l, d.shapes), d.curveSegments),
  },
  ExtrudeGeometry: {
    gen: (r) => ({
      shapes: shapesDesc(r),
      options: r.chance(0.15) ? undefined : {
        curveSegments: pick(r, [undefined, 1, 4, 8]), steps: pick(r, [undefined, 1, 2, 3]), depth: pick(r, [undefined, 0, 1, 2.5, -1]),
        bevelEnabled: flag(r), bevelThickness: pick(r, [undefined, 0, 0.1, 0.5]), bevelSize: pick(r, [undefined, 0, 0.05, 0.4]),
        bevelOffset: pick(r, [undefined, 0, 0.1, -0.1]), bevelSegments: pick(r, [undefined, 0, 1, 2, 4]),
        path: r.chance(0.3) ? pathDesc(r) : undefined, uvgen: r.chance(0.25),
      },
    }),
    make: (l, d) => {
      const o = d.options;
      const options = o && {
        ...(o.curveSegments !== undefined ? { curveSegments: o.curveSegments } : {}), ...(o.steps !== undefined ? { steps: o.steps } : {}),
        ...(o.depth !== undefined ? { depth: o.depth } : {}), ...(o.bevelEnabled !== undefined ? { bevelEnabled: o.bevelEnabled } : {}),
        ...(o.bevelThickness !== undefined ? { bevelThickness: o.bevelThickness } : {}), ...(o.bevelSize !== undefined ? { bevelSize: o.bevelSize } : {}),
        ...(o.bevelOffset !== undefined ? { bevelOffset: o.bevelOffset } : {}), ...(o.bevelSegments !== undefined ? { bevelSegments: o.bevelSegments } : {}),
        ...(o.path ? { extrudePath: buildPath(l, o.path) } : {}), ...(o.uvgen ? { UVGenerator: uvGenerator(l) } : {}),
      };
      return new (ctor(l, 'ExtrudeGeometry'))(buildShapes(l, d.shapes), options);
    },
  },
};

/** The harness argument kind (`g.BoxGeometry`, ...) producing a random geometry of that class, with fixed uuids. */
for (const cls of GEOMETRY_CLASSES) {
  const key = `${cls}D`;
  const recipe = RECIPES[cls]!;
  MAKE[key] = (l, d) => {
    const g = recipe.make(l, d[0]) as Any;
    g.uuid = 'uuid-geo';
    return g;
  };
  // Parameters for which three itself throws are drawn again: the differential tests compare behaviour, `throwing` (below) the throws.
  EXTRA[key] = (r) => {
    for (let attempt = 0; attempt < 200; attempt++) {
      const d = [recipe.gen(r)] as unknown as number[];
      try { MAKE[key]!(REAL, d); return d; } catch { /* draw again */ }
    }
    throw new Error(`no constructible random parameters for ${cls}`);
  };
  KINDS[`g.${cls}`] = maker(key);
}

/** Builds the described geometry of `cls` in `lib` (what a `g.<cls>` spec builds), for tests that loop themselves. */
export const makeGeometry = (lib: Lib, cls: string, d: unknown[]): Any => MAKE[`${cls}D`]!(lib, d as number[]);
/** The shapes a geometry's `parameters` hold, by uuid (the map three's loaders pass to ShapeGeometry / ExtrudeGeometry `fromJSON`). */
export const shapesByUuid = (geometry: Any): Record<string, Any> => {
  const shapes = geometry.parameters.shapes;
  return Object.fromEntries((Array.isArray(shapes) ? shapes : [shapes]).map((s: Any) => [s.uuid, s]));
};
