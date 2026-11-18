// Independent f64 test oracle for scene.odin: world spheres per generation and ray-hit validation.

const R_EPS = 1e-3; // radius slack for f32 vs f64 grazing hits
const T_EPS = 0.05; // distance slack; a torn or stale read is off by whole units (0.37 rad per generation)

const parentOf = (i) => (i === 0 ? -1 : (i - 1) >> 2);

const f = Math.fround;

/**
 * Mirrors scene.odin local_matrix. Trig arguments are rounded to f32 exactly as Odin computes them
 * (an f32 argument error of 1e-4 rad at |x|~3000 would otherwise shift spheres by ~1e-3).
 */
const localMatrix = (i, gen) => {
  const r = 2 + (i % 7);
  const a = f(f(f(gen % 64) * f(0.37)) + f(f(i % 64) * f(0.05)));
  const scale = 0.9 + 0.1 * Math.sin(i % 13);
  const c = Math.cos(a) * scale, s = Math.sin(a) * scale;
  return { scale, m: [c, 0, -s, 0, 0, scale, 0, 0, s, 0, c, 0, Math.cos(f(i * f(0.7))) * r, Math.sin(f(i * f(1.3))) * 0.5, Math.sin(f(i * f(0.7))) * r, 1] };
};

const mul = (a, b) => {
  const out = new Array(16);
  for (let col = 0; col < 4; col++) for (let row = 0; row < 4; row++) {
    let sum = 0;
    for (let k = 0; k < 4; k++) sum += a[k * 4 + row] * b[col * 4 + k];
    out[col * 4 + row] = sum;
  }
  return out;
};

/** Sphere centers and radii for every object at `gen`. */
export const worldSpheres = (count, baseRadius, gen) => {
  const world = new Array(count), radius = new Float64Array(count), centers = new Float64Array(count * 3);
  for (let i = 0; i < count; i++) {
    const { m, scale } = localMatrix(i, gen);
    const p = parentOf(i);
    world[i] = p < 0 ? m : mul(world[p], m);
    radius[i] = p < 0 ? baseRadius * scale : radius[p] * scale;
    centers.set([world[i][12], world[i][13], world[i][14]], i * 3);
  }
  return { centers, radius };
};

const intersect = (spheres, i, ray, r) => {
  const lx = spheres.centers[i * 3] - ray.o[0], ly = spheres.centers[i * 3 + 1] - ray.o[1], lz = spheres.centers[i * 3 + 2] - ray.o[2];
  const b = lx * ray.d[0] + ly * ray.d[1] + lz * ray.d[2];
  const px = lx - b * ray.d[0], py = ly - b * ray.d[1], pz = lz - b * ray.d[2];
  const disc = r * r - (px * px + py * py + pz * pz);
  if (disc < 0) return Infinity;
  const t = b - Math.sqrt(disc);
  return t < 0 ? Infinity : t;
};

/** True when `hit` ({index, t}) is a correct nearest hit for `ray` against `spheres`, within f32 slack. */
export const isValidHit = (spheres, ray, hit) => {
  let certainBest = Infinity;
  for (let i = 0; i < spheres.radius.length; i++) certainBest = Math.min(certainBest, intersect(spheres, i, ray, spheres.radius[i] - R_EPS));
  if (hit.index < 0) return certainBest === Infinity;
  const t = intersect(spheres, hit.index, ray, spheres.radius[hit.index] + R_EPS);
  return t !== Infinity && Math.abs(t - hit.t) < T_EPS && hit.t <= certainBest + T_EPS;
};

/** Oracle view of a hit, for mismatch reports: exact-radius nearest hit and the returned sphere's own t. */
export const explainHit = (spheres, ray, hit) => {
  let best = { index: -1, t: Infinity };
  for (let i = 0; i < spheres.radius.length; i++) {
    const t = intersect(spheres, i, ray, spheres.radius[i]);
    if (t < best.t) best = { index: i, t };
  }
  return { oracleBest: best, returnedSphereT: hit.index < 0 ? null : intersect(spheres, hit.index, ray, spheres.radius[hit.index]) };
};

/** Deterministic rays from a sphere of radius 80 towards points near the scene center. */
export const makeRay = (rng) => {
  const point = (scale) => [(rng() * 2 - 1) * scale, (rng() * 2 - 1) * scale, (rng() * 2 - 1) * scale];
  const dirTo = (from, to) => {
    const v = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    const len = Math.hypot(...v);
    return v.map((x) => x / len);
  };
  const o = dirTo([0, 0, 0], point(1)).map((x) => x * 80);
  return { o, d: dirTo(o, point(12)) };
};

export const mulberry32 = (seed) => () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
};
