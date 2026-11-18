// Fixtures for the object and Raycaster differential tests: random geometries, rays, raycasters and objects (Line, Points,
// Sprite, LOD, Bone, ClippingGroup, Skeleton, and the Mesh family), built identically from plain number data by each library.
// Registers the classes missing from the harness's LOCUS table and the `ob.*` argument kinds with their MAKE / EXTRA recipes.
import { EXTRA, KINDS, LOCUS, MAKE, REAL, GEO_HEADER, buildGeometry, num, small, unit3, val } from './diff-harness.ts';
import type { Lib, Rng, Spec } from './diff-harness.ts';
import { ctor, place, placement, PLACEMENT } from './camera-light-fixtures.ts';
import { Raycaster } from '../../js/src/core/Raycaster.ts';
import { Mesh } from '../../js/src/objects/Mesh.ts';
import { Line } from '../../js/src/objects/Line.ts';
import { LineSegments } from '../../js/src/objects/LineSegments.ts';
import { LineLoop } from '../../js/src/objects/LineLoop.ts';
import { Points } from '../../js/src/objects/Points.ts';
import { Sprite } from '../../js/src/objects/Sprite.ts';
import { Bone } from '../../js/src/objects/Bone.ts';
import { Skeleton } from '../../js/src/objects/Skeleton.ts';
import { SkinnedMesh } from '../../js/src/objects/SkinnedMesh.ts';
import { InstancedMesh } from '../../js/src/objects/InstancedMesh.ts';
import { BatchedMesh } from '../../js/src/objects/BatchedMesh.ts';
import { LOD } from '../../js/src/objects/LOD.ts';
import { ClippingGroup } from '../../js/src/objects/ClippingGroup.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface
type Make = (l: Lib, d: number[]) => unknown;

import * as THREE from 'three';
import { ClippingGroup as REAL_CLIPPING_GROUP } from 'three/webgpu';

// ClippingGroup is only exported by three's webgpu entry
Object.assign(REAL, { ClippingGroup: REAL_CLIPPING_GROUP });
Object.assign(LOCUS, { Raycaster, Mesh, Line, LineSegments, LineLoop, Points, Sprite, Bone, Skeleton, SkinnedMesh, InstancedMesh, BatchedMesh, LOD, ClippingGroup });

export { PLACEMENT, place, placement, ctor };

const L = (l: Lib, name: string) => ctor(l, name);

// ---------------------------------------------------------------- geometry

/** Geometry fixture options: which attribute/index layout to force (undefined = random). */
export interface GeoOptions { vertices?: number; indexed?: boolean; normal?: boolean; uv?: boolean; interleaved?: boolean; groups?: boolean; morph?: boolean; drawRange?: boolean }

/** A geometry in the harness's `geometryData` layout (see buildGeometry) with coordinates in [-3, 3], so rays aimed near the origin hit often. */
export const objGeoData = (r: Rng, o: GeoOptions = {}): number[] => {
  const nv = o.vertices ?? r.int(2, 5) * 3 - (r.chance(0.1) ? 1 : 0);
  const indexed = o.indexed ?? r.chance(0.5);
  const indexKind = indexed ? r.pick([1, 2, 3]) : 0;
  const normal = (o.normal ?? r.chance(0.5)) ? 1 : 0, uv = (o.uv ?? r.chance(0.5)) ? 1 : 0, interleaved = (o.interleaved ?? r.chance(0.15)) ? 1 : 0;
  const groups = (o.groups ?? r.chance(0.4)) ? r.int(1, 3) : 0;
  const morph = (o.morph ?? r.chance(0.2)) ? 1 : 0;
  const nIndex = indexed ? r.int(1, 6) * 3 : 0;
  const drawRange = o.drawRange ?? r.chance(0.25);
  const coord = (): number => (r.chance(0.02) ? num(r) : (r.next() - 0.5) * 6);
  return [
    nv, indexKind, normal, uv, interleaved, groups, drawRange ? r.int(0, 4) : 0, drawRange ? r.int(0, 9) : -1, morph, 0, nIndex,
    ...Array.from({ length: nv * 3 }, coord),
    ...(normal ? Array.from({ length: nv }, () => unit3(r)).flat() : []),
    ...(uv ? Array.from({ length: nv * 2 }, () => r.next()) : []),
    ...Array.from({ length: nIndex }, () => r.int(0, Math.max(0, nv - 1))),
    ...Array.from({ length: groups * 3 }, (_, i) => (i % 3 === 2 ? r.int(0, 2) : r.int(0, 9))),
    ...(morph ? Array.from({ length: nv * 3 }, () => small(r)) : []),
  ];
};

/** Number of numbers the geometry block starting at `at` occupies (read from its header). */
export const geoLength = (d: number[], at: number): number => {
  const [nv, , normal, uv, , groups, , , morph, , nIndex] = d.slice(at, at + GEO_HEADER) as [number, number, number, number, number, number, number, number, number, number, number];
  return GEO_HEADER + nv * 3 + (normal ? nv * 3 : 0) + (uv ? nv * 2 : 0) + nIndex + groups * 3 + (morph ? nv * 3 : 0);
};

/** The library's BufferGeometry for the geometry block of `d` starting at `at`. */
export const geoAt = (l: Lib, d: number[], at: number): Any => buildGeometry('BufferGeometry')(l, d.slice(at, at + geoLength(d, at)));

/** Adds skinIndex / skinWeight attributes (4 per vertex) to `geometry`, bone indices below `bones` (sometimes beyond), from `d` at `at`. */
export const skinGeometry = (l: Lib, geometry: Any, d: number[], at: number): void => {
  const count = geometry.attributes.position.count;
  geometry.setAttribute('skinIndex', new (L(l, 'Uint16BufferAttribute'))(d.slice(at, at + count * 4), 4));
  geometry.setAttribute('skinWeight', new (L(l, 'Float32BufferAttribute'))(d.slice(at + count * 4, at + count * 8), 4));
};

// ---------------------------------------------------------------- rays and raycasters

/** [origin(3), target(3), mode, near, far, lineThreshold, pointsThreshold, layerMask, cameraKind, camera TRS(9), ndc(2), fov, zoom]. */
export const raycasterData = (r: Rng): number[] => {
  const origin = [(r.next() - 0.5) * 16, (r.next() - 0.5) * 16, (r.next() - 0.5) * 16];
  const target = [(r.next() - 0.5) * 3, (r.next() - 0.5) * 3, (r.next() - 0.5) * 3];
  return [
    ...origin, ...target, r.pick([0, 0, 0, 1, 2]), r.chance(0.7) ? 0 : r.next() * 10, r.chance(0.7) ? Infinity : 5 + r.next() * 20,
    r.chance(0.2) ? r.next() * 0.2 : r.next() * 3, r.chance(0.2) ? r.next() * 0.2 : r.next() * 3, r.pick([1, 1, 1, 1, 2, 3, -1]),
    r.pick([0, 1, 1, 2, 2, 3, 4]), small(r) * 2, small(r) * 2, small(r) * 2 + 5, r.next() * 3, r.next() * 3, r.next() * 3, 1, 1, 1,
    r.next() * 2 - 1, r.next() * 2 - 1, 20 + r.next() * 80, 0.5 + r.next() * 2,
  ];
};
// mode: 0 aimed at the target, 1 random direction, 2 aimed with a non-unit length

const buildRaycaster = (l: Lib, d: number[]): Any => {
  const V3 = L(l, 'Vector3');
  const o = d.slice(0, 3), t = d.slice(3, 6);
  let dir = [t[0]! - o[0]!, t[1]! - o[1]!, t[2]! - o[2]!];
  const len = Math.hypot(...dir) || 1;
  if (d[6] === 1) dir = [d[3]! - 0.5, d[4]! - 0.5, d[5]!].map((x) => x / (Math.hypot(d[3]! - 0.5, d[4]! - 0.5, d[5]!) || 1));
  else if (d[6] === 0) dir = dir.map((x) => x / len);
  const rc = new (L(l, 'Raycaster'))(new V3(...o), new V3(...dir), d[7], d[8]);
  rc.params.Line.threshold = d[9];
  rc.params.Points.threshold = d[10];
  rc.layers.mask = d[11];
  const kind = d[12]!;
  if (kind > 0) {
    const cam = kind === 2 || kind === 4 ? new (L(l, 'OrthographicCamera'))(-5, 5, 5, -5, 0.1, 100) : new (L(l, 'PerspectiveCamera'))(d[24], 1.3, 0.1, 100);
    cam.zoom = d[25];
    cam.position.set(d[13], d[14], d[15]);
    cam.rotation.set(d[16], d[17], d[18]);
    cam.updateProjectionMatrix();
    cam.updateMatrixWorld(true);
    if (kind >= 3) rc.setFromCamera(new (L(l, 'Vector2'))(d[22], d[23]), cam);
    else rc.camera = cam;
  }
  return rc;
};

// ---------------------------------------------------------------- objects

const MATERIAL_SIDES = [0, 1, 2];
/** [mode (0 default, 1 one material, 2 array of 2 or 3), side/flag picks] */
const matMode = (r: Rng): number[] => [r.pick([0, 1, 2]), r.int(0, 2), r.int(0, 2), r.int(0, 2)];
const materialFor = (l: Lib, cls: string, d: number[], at: number): Any => {
  const mode = d[at]!;
  if (mode === 0) return undefined;
  const make = (side: number) => { const m = new (L(l, cls))(); m.side = MATERIAL_SIDES[side]; return m; };
  return mode === 1 ? make(d[at + 1]!) : [make(d[at + 1]!), make(d[at + 2]!), make(d[at + 3]!)];
};

/** Line family: [placement, material mode (4), geometry]. */
const lineData = (r: Rng): number[] => [...placement(r), ...matMode(r), ...objGeoData(r)];
const lineMake = (cls: string): Make => (l, d) => {
  const geometry = geoAt(l, d, PLACEMENT + 4);
  return place(l, new (L(l, cls))(geometry, materialFor(l, 'LineBasicMaterial', d, PLACEMENT)), d, 0);
};
const pointsData = lineData;
const pointsMake: Make = (l, d) => place(l, new (L(l, 'Points'))(geoAt(l, d, PLACEMENT + 4), materialFor(l, 'PointsMaterial', d, PLACEMENT)), d, 0);

/** Sprite: [placement, rotation, sizeAttenuation, center x, y]. */
const spriteData = (r: Rng): number[] => [...placement(r), r.chance(0.5) ? 0 : (r.next() - 0.5) * 6, r.int(0, 1), r.next(), r.next()];
const spriteMake: Make = (l, d) => {
  const material = new (L(l, 'SpriteMaterial'))();
  material.rotation = d[PLACEMENT]!;
  material.sizeAttenuation = d[PLACEMENT + 1] === 1;
  const sprite = place(l, new (L(l, 'Sprite'))(material), d, 0);
  sprite.center.set(d[PLACEMENT + 2], d[PLACEMENT + 3]);
  return sprite;
};

/** LOD level: [distance, hysteresis, visible, kind (0 Object3D, 1 Line, 2 Points, 3 Group), 12 coordinates]. */
const LEVEL = 16;
const lodData = (r: Rng): number[] => {
  const n = r.pick([0, 1, 2, 3, 3, 4]);
  return [...placement(r), n, ...Array.from({ length: n }, () => [r.chance(0.1) ? -r.int(0, 20) : r.int(0, 20) + (r.chance(0.5) ? r.next() : 0), r.chance(0.5) ? 0 : r.next() * 0.5, r.int(0, 1), r.int(0, 3), ...Array.from({ length: 12 }, () => (r.next() - 0.5) * 6)]).flat()];
};
const levelObject = (l: Lib, d: number[], at: number): Any => {
  const kind = d[at + 3]!;
  if (kind === 0) return new (L(l, 'Object3D'))();
  if (kind === 3) return new (L(l, 'Group'))();
  const geometry = new (L(l, 'BufferGeometry'))();
  geometry.setAttribute('position', new (L(l, 'Float32BufferAttribute'))(d.slice(at + 4, at + 16), 3));
  return new (L(l, kind === 1 ? 'Line' : 'Points'))(geometry);
};
const lodMake: Make = (l, d) => {
  const lod = new (L(l, 'LOD'))();
  const n = d[PLACEMENT]!;
  for (let i = 0; i < n; i++) {
    const at = PLACEMENT + 1 + i * LEVEL;
    const object = levelObject(l, d, at);
    object.visible = d[at + 2] === 1;
    lod.addLevel(object, d[at], d[at + 1]);
  }
  return place(l, lod, d, 0);
};

const boneMake: Make = (l, d) => place(l, new (L(l, 'Bone'))(), d, 0);
const clippingMake: Make = (l, d) => {
  const group = place(l, new (L(l, 'ClippingGroup'))(), d, 0);
  group.enabled = d[PLACEMENT] === 1;
  return group;
};

/** Skeleton: [placement of the root, nBones, boneInverses mode, then per bone: TRS(9), parent index]. */
const BONE = 10;
const skeletonData = (r: Rng): number[] => {
  const n = r.pick([0, 1, 2, 3, 3, 4, 5]);
  return [...placement(r), n, r.pick([0, 0, 1, 2]), ...Array.from({ length: n }, (_, i) => [...Array.from({ length: 3 }, () => small(r)), ...Array.from({ length: 3 }, () => r.next() * 3 - 1.5), ...Array.from({ length: 3 }, () => (r.chance(0.7) ? 1 : 0.5 + r.next())), i === 0 || r.chance(0.2) ? -1 : r.int(0, i - 1)]).flat()];
};
/** The bones of a skeleton fixture, in a hierarchy under a placed root Group (bone i has uuid `bone-i` and name `b<i>`). */
export const bonesOf = (l: Lib, d: number[]): { root: Any; bones: Any[] } => {
  const root = place(l, new (L(l, 'Group'))(), d, 0);
  const n = d[PLACEMENT]!;
  const bones: Any[] = [];
  for (let i = 0; i < n; i++) {
    const at = PLACEMENT + 2 + i * BONE;
    const bone = new (L(l, 'Bone'))();
    bone.uuid = `bone-${i}`;
    bone.name = `b${i}`;
    bone.position.set(d[at], d[at + 1], d[at + 2]);
    bone.rotation.set(d[at + 3], d[at + 4], d[at + 5]);
    bone.scale.set(d[at + 6], d[at + 7], d[at + 8]);
    (d[at + 9]! < 0 ? root : bones[d[at + 9]!]).add(bone);
    bones.push(bone);
  }
  root.updateMatrixWorld(true);
  return { root, bones };
};
const skeletonMake: Make = (l, d) => {
  const { bones } = bonesOf(l, d);
  const mode = d[PLACEMENT + 1]!;
  const inverses = mode === 0 ? undefined : bones.slice(0, mode === 1 ? bones.length : 1).map((b) => b.matrixWorld.clone().multiplyScalar(0.5));
  const skeleton = inverses === undefined ? new (L(l, 'Skeleton'))(bones) : new (L(l, 'Skeleton'))(bones, inverses);
  skeleton.uuid = 'uuid-skeleton';
  return skeleton;
};
/** `{ uuid: bone }` of a skeleton fixture, for Skeleton.fromJSON (plus a missing uuid is requested by the JSON). */
const boneRecordMake: Make = (l, d) => Object.fromEntries(bonesOf(l, d).bones.map((b) => [b.uuid, b]));

// ---------------------------------------------------------------- Mesh family

/** SkinnedMesh: [placement, bind kind (0 none, 1 bind(skeleton), 2 bind(skeleton, matrix)), 16 matrix numbers, skeleton data..., geometry, skin data]. */
const skinnedData = (r: Rng): number[] => {
  // bones close to their bind pose, so the deformed mesh stays near the ray fixtures' region
  const skeleton = skeletonData(r).map((x, i) => { const k = i - PLACEMENT - 2; return k >= 0 && k % BONE < 6 ? x * (k % BONE < 3 ? 0.15 : 0.2) : x; });
  const geometry = objGeoData(r, { vertices: r.int(2, 5) * 3, morph: false });
  const nv = geometry[0]!;
  const nBones = skeleton[PLACEMENT]!;
  return [
    ...placement(r), r.pick([0, 1, 1, 1, 2]), ...Array.from({ length: 16 }, () => r.next() * 2 - 0.5), skeleton.length,
    ...skeleton, ...geometry,
    ...Array.from({ length: nv * 4 }, () => (r.chance(0.004) ? r.int(0, 9) : r.int(0, Math.max(0, nBones - 1)))),
    ...Array.from({ length: nv * 4 }, () => (r.chance(0.3) ? 0 : r.chance(0.05) ? num(r) : r.next())),
  ];
};
const skinnedMake: Make = (l, d) => {
  const at = PLACEMENT + 18;
  const skeletonLength = d[PLACEMENT + 17]!;
  const skeletonD = d.slice(at, at + skeletonLength);
  const geoAtIndex = at + skeletonLength;
  const geometry = geoAt(l, d, geoAtIndex);
  skinGeometry(l, geometry, d, geoAtIndex + geoLength(d, geoAtIndex));
  const mesh = new (L(l, 'SkinnedMesh'))(geometry, materialFor(l, 'MeshBasicMaterial', [1, 2], 0));
  const { bones } = bonesOf(l, skeletonD);
  const skeleton = new (L(l, 'Skeleton'))(bones);
  place(l, mesh, d, 0);
  const kind = d[PLACEMENT]!;
  if (kind === 1) mesh.bind(skeleton);
  else if (kind === 2) mesh.bind(skeleton, new (L(l, 'Matrix4'))().fromArray(d.slice(PLACEMENT + 1, PLACEMENT + 17)));
  else mesh.skeleton = skeleton;
  return mesh;
};

/** InstancedMesh: [placement, count, morph flag, geometry, per instance: 16 matrix numbers + 3 color numbers]. */
const instancedData = (r: Rng): number[] => {
  const count = r.int(0, 4);
  const geometry = objGeoData(r, { morph: r.chance(0.3) });
  return [
    ...placement(r), count, r.int(0, 2), ...geometry,
    ...Array.from({ length: count }, () => {
      const m = new (L(LOCUS, 'Matrix4'))().compose(new (L(LOCUS, 'Vector3'))(small(r), small(r), small(r)), new (L(LOCUS, 'Quaternion'))().setFromEuler(new (L(LOCUS, 'Euler'))(r.next() * 3, r.next() * 3, r.next() * 3)), new (L(LOCUS, 'Vector3'))(0.3 + r.next() * 2, 0.3 + r.next() * 2, 0.3 + r.next() * 2));
      return [...m.elements, r.next(), r.next(), r.next()];
    }).flat(),
  ];
};
const instancedMake: Make = (l, d) => {
  const count = d[PLACEMENT]!;
  const at = PLACEMENT + 2;
  const geometry = geoAt(l, d, at);
  const mesh = new (L(l, 'InstancedMesh'))(geometry, materialFor(l, 'MeshBasicMaterial', [1, 2], 0), count);
  const base = at + geoLength(d, at);
  for (let i = 0; i < count; i++) {
    const row = d.slice(base + i * 19, base + i * 19 + 19);
    mesh.setMatrixAt(i, new (L(l, 'Matrix4'))().fromArray(row.slice(0, 16)));
    if (d[PLACEMENT + 1] === 1) mesh.setColorAt(i, new (L(l, 'Color'))(row[16], row[17], row[18]));
  }
  return place(l, mesh, d, 0);
};

/** BatchedMesh: [placement, maxInstances, maxVertices, maxIndices (-1 = default), indexed, nGeometries, instance count, geometry blocks...]. */
const batchedData = (r: Rng, indexed = r.chance(0.6)): number[] => {
  const nGeo = r.int(0, 3);
  const blocks = Array.from({ length: nGeo }, () => objGeoData(r, { indexed, normal: true, uv: false, interleaved: r.chance(0.1), groups: false, morph: false, drawRange: false, vertices: r.int(1, 4) * 3 }));
  const vertices = blocks.reduce((s, b) => s + b[0]!, 0);
  const indices = blocks.reduce((s, b) => s + b[10]!, 0);
  return [
    ...placement(r), r.int(1, 6), vertices + r.int(0, 4) - (r.chance(0.1) ? 2 : 0), r.chance(0.3) ? -1 : indices + r.int(0, 6), indexed ? 1 : 0, nGeo, r.int(0, 5), ...blocks.flat(),
  ];
};
const batchedMake: Make = (l, d) => {
  const maxIndices = d[PLACEMENT + 2]!;
  const mesh = new (L(l, 'BatchedMesh'))(d[PLACEMENT], d[PLACEMENT + 1], maxIndices === -1 ? undefined : maxIndices);
  let at = PLACEMENT + 6;
  const ids: number[] = [];
  try {
    for (let i = 0; i < d[PLACEMENT + 4]!; i++) { ids.push(mesh.addGeometry(geoAt(l, d, at))); at += geoLength(d, at); }
    for (let i = 0; i < d[PLACEMENT + 5]! && ids.length > 0; i++) {
      const id = mesh.addInstance(ids[i % ids.length]);
      mesh.setMatrixAt(id, new (L(l, 'Matrix4'))().makeTranslation(i, i * 0.5, -i));
    }
  } catch { /* an over-full fixture is still a (partial) mesh both libraries share */ }
  return place(l, mesh, d, 0);
};
/** One geometry for BatchedMesh.addGeometry / setGeometryAt: position + normal (+ index when `indexed`), no groups or morphs. */
const batchGeometryData = (indexed: boolean) => (r: Rng): number[] => objGeoData(r, { indexed, normal: true, uv: false, interleaved: r.chance(0.1), groups: false, morph: false, drawRange: false, vertices: r.int(1, 4) * 3 });

// ---------------------------------------------------------------- scenes for Raycaster

const SCENE_KINDS = ['Line', 'LineSegments', 'LineLoop', 'Points', 'Sprite', 'LOD', 'Bone', 'ClippingGroup', 'Group', 'Mesh', 'Mesh', 'InstancedMesh'] as const;
const sceneChild = (r: Rng): number[] => {
  const kind = r.int(0, SCENE_KINDS.length - 1);
  const data = DATA[SCENE_KINDS[kind] === 'Group' || SCENE_KINDS[kind] === 'Bone' || SCENE_KINDS[kind] === 'ClippingGroup' ? 'Bone' : SCENE_KINDS[kind] === 'Mesh' ? 'MeshObj' : SCENE_KINDS[kind]!]!(r);
  return [kind, r.int(0, 3), r.int(-1, 1), data.length, ...data];
};
/** Scene: [placement, n, children (kind, layer mask exponent, visible (-1 hidden), data length, data)...] under a Group root. */
const sceneData = (r: Rng): number[] => [...placement(r), ...(() => { const kids = Array.from({ length: r.int(1, 4) }, () => sceneChild(r)); return [kids.length, ...kids.flat()]; })()];
const sceneMake: Make = (l, d) => {
  const root = place(l, new (L(l, 'Group'))(), d, 0);
  let at = PLACEMENT + 1;
  for (let i = 0; i < d[PLACEMENT]!; i++) {
    const [kind, layer, visible, length] = d.slice(at, at + 4) as [number, number, number, number];
    const data = d.slice(at + 4, at + 4 + length);
    at += 4 + length;
    const name = SCENE_KINDS[kind]!;
    const object = MAKE[name === 'Group' || name === 'ClippingGroup' ? name : name === 'Mesh' ? 'MeshObj' : name]!(l, data) as Any;
    object.layers.set(layer);
    if (visible < 0) object.visible = false;
    root.add(object);
    if (i % 2 === 0 && root.children.length > 1) root.children[0].add(object);
  }
  return root;
};

/** Mesh: [placement, material mode (4), geometry]. */
const MESH_DATA = lineData;
const meshMake: Make = (l, d) => place(l, new (L(l, 'Mesh'))(geoAt(l, d, PLACEMENT + 4), materialFor(l, 'MeshBasicMaterial', d, PLACEMENT)), d, 0);

/** The children of a scene root (also the nested ones), as a flat list of objects for intersectObjects. */
const sceneListMake: Make = (l, d) => { const root = sceneMake(l, d) as Any; return [...root.children]; };

const DATA: Record<string, (r: Rng) => number[]> = {
  Line: lineData, LineSegments: lineData, LineLoop: lineData, Points: pointsData, Sprite: spriteData, LOD: lodData, Bone: (r) => placement(r),
  ClippingGroup: (r) => [...placement(r), r.int(0, 1)], Group: (r) => placement(r), Skeleton: skeletonData, SkeletonBones: skeletonData,
  SkinnedMesh: skinnedData, InstancedMesh: instancedData, BatchedMesh: (r) => batchedData(r), BatchedMeshPlain: (r) => batchedData(r, false), MeshObj: MESH_DATA,
  Raycaster: raycasterData, Scene: sceneData, SceneList: sceneData,
};
const OBJECT_MAKE: Record<string, Make> = {
  Line: lineMake('Line'), LineSegments: lineMake('LineSegments'), LineLoop: lineMake('LineLoop'), Points: pointsMake, Sprite: spriteMake, LOD: lodMake, Bone: boneMake,
  ClippingGroup: clippingMake, Group: (l, d) => place(l, new (L(l, 'Group'))(), d, 0), Skeleton: skeletonMake, SkeletonBones: boneRecordMake,
  SkinnedMesh: skinnedMake, InstancedMesh: instancedMake, BatchedMesh: batchedMake, BatchedMeshPlain: batchedMake, MeshObj: meshMake, Raycaster: buildRaycaster, Scene: sceneMake, SceneList: sceneListMake,
};
Object.assign(EXTRA, DATA, {
  BatchGeoIndexed: batchGeometryData(true), BatchGeoPlain: batchGeometryData(false),
});
Object.assign(MAKE, OBJECT_MAKE, {
  BatchGeoIndexed: (l: Lib, d: number[]) => geoAt(l, d, 0), BatchGeoPlain: (l: Lib, d: number[]) => geoAt(l, d, 0),
});
const make = (cls: string) => (r: Rng): Spec => ({ k: 'make', cls, d: (EXTRA[cls] as (r: Rng) => number[])(r) });
for (const cls of [...Object.keys(DATA), 'BatchGeoIndexed', 'BatchGeoPlain']) (KINDS as Record<string, (r: Rng) => Spec>)[`ob.${cls}`] = make(cls);

/** Argument kinds shared by the object subjects. */
Object.assign(KINDS, {
  /** The target array of raycast / intersectObject(s): always empty, filled by the call. */
  ints: (): Spec => ({ k: 'arr', d: [] }),
  /** A raycaster (see raycasterData). */
  rc: make('Raycaster'),
  /** A raycaster whose ray is aimed at the scene's centre and has no near/far limits or camera quirks (for the mixed-scene hit test). */
  ob_raycaster_hit: (r: Rng): Spec => ({ k: 'make', cls: 'Raycaster', d: raycasterData(r).map((x, i) => (i === 6 ? 0 : i === 7 ? 0 : i === 8 ? Infinity : i === 11 ? 15 : i === 12 ? (x % 2 === 0 ? 1 : 3) : x)) }),
  /** Plain-object stand-ins for renderer, material and scene arguments of onBeforeRender / onBeforeShadow. */
  brenderer: (r: Rng): Spec => ({ k: 'json', v: r.chance(0.4) ? { isWebGPURenderer: true } : {} }),
  bmaterial: (r: Rng): Spec => ({ k: 'json', v: { wireframe: r.chance(0.3), transparent: r.chance(0.5) } }),
  /** An instance / geometry id: mostly valid small ids, sometimes out of range. */
  iid: (r: Rng): Spec => val(r.chance(0.1) ? r.pick([-1, 7, 99, 1.5, NaN]) : r.int(0, 3)),
  /** A new maximum instance count or vertex/index size. */
  maxn: (r: Rng): Spec => val(r.chance(0.1) ? r.pick([0, 1, -1]) : r.int(1, 40)),
  /** A bone or other name picked from the fixtures (`b0`.. , unknown names too). */
  bname: (r: Rng): Spec => val(r.pick(['b0', 'b1', 'b2', 'b3', 'zz', ''])),
  /** A morph influence holder for InstancedMesh.setMorphAt / getMorphAt. */
  morphobj: (r: Rng): Spec => ({ k: 'json', v: { morphTargetInfluences: Array.from({ length: r.int(0, 3) }, () => r.next()) } }),
  /** A custom sort for BatchedMesh.setCustomSort. */
  sortfn: (r: Rng): Spec => val(r.chance(0.3) ? null : r.pick([(list: { z: number }[]) => list.sort((a, b) => b.z - a.z), function (this: unknown, list: unknown[]) { list.reverse(); }])),
  bonearr: (r: Rng): Spec => ({ k: 'arr', d: Array.from({ length: r.int(0, 2) }, () => 0) }),
  planes: (r: Rng): Spec => ({ k: 'tval', v: { planes: Array.from({ length: r.int(0, 3) }, () => [...unit3(r), small(r)]) } }),
  skjson: (r: Rng): Spec => ({ k: 'json', v: { uuid: `u-${r.int(0, 9)}`, bones: Array.from({ length: r.int(0, 4) }, (_, i) => (r.chance(0.15) ? 'missing' : `bone-${i}`)), boneInverses: Array.from({ length: 4 }, () => Array.from({ length: 16 }, () => r.next())) } }),
});
