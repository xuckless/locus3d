// Fixtures for the animation runtime differential tests: random object trees, clips and operation sequences (mixer, action, group, property
// binding and property mixer ops), built identically from plain data by real three and locus3d, plus the full observable state of a world.
// A sequence is played on both worlds; after every operation the result, the thrown error, the console output, the emitted events and the
// state of every animated property of every object (and of the mixer's caches) are compared with Object.is.
import { LOCUS, REAL, Rng, withSeededRandom, quietly, firstDiff } from './diff-harness.ts';
import './object-fixtures.ts';
import { FrameCommit, defaultFrameParams } from '../../js/src/renderers/frame-commit.ts';
import { fakeRuntime } from '../runtime/unit/fake-runtime.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface

// ---------------------------------------------------------------- recipes

export type RootKind = 'Object3D' | 'Group' | 'Scene';
export type NodeKind = 'Object3D' | 'Group' | 'Mesh' | 'SkinnedMesh';
export type TrackClass = 'NumberKeyframeTrack' | 'VectorKeyframeTrack' | 'QuaternionKeyframeTrack' | 'ColorKeyframeTrack' | 'BooleanKeyframeTrack' | 'StringKeyframeTrack';
/** How a track names its node: by name, sanitized name, uuid, with a parent directory, not at all (the root) or a node that does not exist. */
export type NodeRef = 'name' | 'sanitized' | 'uuid' | 'dir' | 'none' | 'missing';

export interface NodeRecipe {
  kind: NodeKind;
  name: string;
  /** Index into the nodes before this one. */
  parent: number;
  pos: number[]; quat: number[]; scale: number[];
  morphs: number;
  /** 0: Mesh default material, 1: standard material with a map, 2: legacy multi material (`material.materials`), 3: array of two materials. */
  material: number;
  bones: number;
}

export interface TrackRecipe {
  cls: TrackClass;
  node: number;
  ref: NodeRef;
  /** What follows the node name: `position`, `material.opacity`, `bones[b1].quaternion`, ... */
  path: string;
  times: number[];
  values: (number | boolean | string)[];
  interpolation: number | undefined;
  /** Bezier tangent offsets, one [x, y] fraction pair per value (times valueSize 2). */
  tangents: number[];
}

export interface ClipRecipe { name: string; duration: number; tracks: TrackRecipe[]; blend: number }

export interface Op { t: 'm' | 'a' | 'g' | 'b' | 'p' | 'w'; m: string; a: number[] }

export interface Recipe {
  rootKind: RootKind;
  nodes: NodeRecipe[];
  clips: ClipRecipe[];
  /** Node indices of an AnimationObjectGroup the mixer animates instead of the root (empty: the mixer animates the root). */
  group: number[];
  /** locus3d renders through FrameCommit over fake engine memory (objects bound to engine slots, deferred matrices). */
  bound: boolean;
  ops: Op[];
}

const NODE_NAMES = ['a', 'b', 'c', 'd', 'e', 'p.q', 'sp ace', 'ñ', 'x-y', '12', 'bone', 'material', 'f[0]', 'g:h'];
const STRINGS = ['', 'x', 'hello', 'a b'];
const MORPH_NAMES = ['m0', 'm1', 'm2'];
const BONE_NAMES = ['b0', 'b1', 'b2'];

const val = (r: Rng): number => (r.chance(0.04) ? r.pick([0, -0, 1e-9, 1e9, -3.5]) : r.chance(0.5) ? r.int(-4, 4) : (r.next() - 0.5) * 8);

/** One track target: its class, path, value size and how many values one keyframe holds. */
interface Target { cls: TrackClass; path: string; size: number }

/** Paths no node has (or that fail to bind): they exercise the warnings and the unavailable getter and setter. */
const INVALID_TARGETS: Target[] = [
  { cls: 'NumberKeyframeTrack', path: 'bogus', size: 1 }, { cls: 'NumberKeyframeTrack', path: 'bones[nope].position[x]', size: 1 },
  { cls: 'NumberKeyframeTrack', path: 'morphTargetInfluences[m0]', size: 1 }, { cls: 'NumberKeyframeTrack', path: 'material.opacity', size: 1 },
];

const nodeTargets = (n: NodeRecipe): Target[] => {
  const t: Target[] = [
    { cls: 'VectorKeyframeTrack', path: 'position', size: 3 }, { cls: 'VectorKeyframeTrack', path: 'scale', size: 3 },
    { cls: 'QuaternionKeyframeTrack', path: 'quaternion', size: 4 }, { cls: 'VectorKeyframeTrack', path: 'rotation', size: 3 },
    { cls: 'NumberKeyframeTrack', path: 'position[x]', size: 1 }, { cls: 'NumberKeyframeTrack', path: 'scale[y]', size: 1 },
    { cls: 'NumberKeyframeTrack', path: 'quaternion[w]', size: 1 }, { cls: 'BooleanKeyframeTrack', path: 'visible', size: 1 },
    { cls: 'StringKeyframeTrack', path: 'name', size: 1 },
  ];
  if (n.kind === 'Mesh' || n.kind === 'SkinnedMesh') {
    if (n.morphs > 0) {
      t.push({ cls: 'NumberKeyframeTrack', path: `morphTargetInfluences[${MORPH_NAMES[0]}]`, size: 1 }, { cls: 'NumberKeyframeTrack', path: 'morphTargetInfluences[1]', size: 1 });
      t.push({ cls: 'VectorKeyframeTrack', path: 'morphTargetInfluences', size: n.morphs });
    }
    t.push(
      { cls: 'NumberKeyframeTrack', path: 'material.opacity', size: 1 }, { cls: 'ColorKeyframeTrack', path: 'material.color', size: 3 },
      { cls: 'NumberKeyframeTrack', path: 'material.roughness', size: 1 }, { cls: 'BooleanKeyframeTrack', path: 'material.visible', size: 1 },
      { cls: 'StringKeyframeTrack', path: 'material.name', size: 1 }, { cls: 'VectorKeyframeTrack', path: 'map.offset', size: 2 },
      { cls: 'NumberKeyframeTrack', path: 'map.rotation', size: 1 }, { cls: 'NumberKeyframeTrack', path: 'materials[0].opacity', size: 1 },
      { cls: 'ColorKeyframeTrack', path: 'materials[1].color', size: 3 }, { cls: 'NumberKeyframeTrack', path: 'material.map.rotation', size: 1 },
    );
  }
  if (n.kind === 'SkinnedMesh') {
    t.push(
      { cls: 'VectorKeyframeTrack', path: 'bones[b0].position', size: 3 }, { cls: 'QuaternionKeyframeTrack', path: 'bones[b1].quaternion', size: 4 },
      { cls: 'VectorKeyframeTrack', path: 'bones[0].scale', size: 3 },
    );
  }
  return t;
};

const trackValues = (r: Rng, target: Target, count: number): (number | boolean | string)[] => {
  const out: (number | boolean | string)[] = [];
  for (let k = 0; k < count; k++) {
    if (target.cls === 'BooleanKeyframeTrack') out.push(r.chance(0.5));
    else if (target.cls === 'StringKeyframeTrack') out.push(r.pick(STRINGS));
    else if (target.cls === 'QuaternionKeyframeTrack') {
      const q = [val(r), val(r), val(r), val(r)];
      const len = Math.hypot(...q) || 1;
      out.push(...(r.chance(0.9) ? q.map((x) => x / len) : q));
    } else if (target.cls === 'ColorKeyframeTrack') out.push(...[0, 1, 2].map(() => (r.chance(0.9) ? r.next() : val(r))));
    else for (let i = 0; i < target.size; i++) out.push(val(r));
  }
  return out;
};

const genTrack = (r: Rng, nodes: NodeRecipe[]): TrackRecipe => {
  const node = r.int(0, nodes.length - 1);
  const targets = nodeTargets(nodes[node]!);
  const target = r.chance(0.08) ? r.pick(INVALID_TARGETS) : r.pick(targets);
  const count = r.int(1, 5);
  const times: number[] = [];
  let t = r.chance(0.7) ? 0 : r.next();
  for (let k = 0; k < count; k++) { times.push(t); t += 0.05 + r.next() * 1.2; }
  const numeric = target.cls !== 'BooleanKeyframeTrack' && target.cls !== 'StringKeyframeTrack';
  const interpolation = r.chance(0.35) ? undefined : r.pick(numeric ? [2300, 2301, 2301, 2302, 2302, 2303] : [2300, 2300, 2300, 2301, 2302]);
  return {
    cls: target.cls, node, ref: node === 0 && r.chance(0.5) ? 'none' : r.pick(['name', 'name', 'name', 'name', 'name', 'name', 'sanitized', 'uuid', 'dir', 'missing']), path: target.path,
    times, values: trackValues(r, target, count), interpolation, tangents: Array.from({ length: count * target.size * 2 }, () => r.next()),
  };
};

const genClip = (r: Rng, nodes: NodeRecipe[], index: number): ClipRecipe => ({
  name: `c${index}`, duration: r.chance(0.7) ? -1 : r.pick([0.5, 1, 2, 3, 0]),
  tracks: Array.from({ length: r.int(0, 5) }, () => genTrack(r, nodes)), blend: r.chance(0.8) ? 2500 : 2501,
});

const genNode = (r: Rng, index: number): NodeRecipe => {
  const kind = r.pick<NodeKind>(['Object3D', 'Group', 'Mesh', 'Mesh', 'SkinnedMesh']);
  const q = [val(r), val(r), val(r), val(r)];
  const len = Math.hypot(...q) || 1;
  return {
    kind, name: r.chance(0.1) ? r.pick(NODE_NAMES) : NODE_NAMES[index % NODE_NAMES.length]!, parent: r.int(0, index - 1),
    pos: [val(r), val(r), val(r)], quat: q.map((x) => x / len), scale: [r.next() * 2 + 0.2, r.next() * 2 + 0.2, r.next() * 2 + 0.2],
    morphs: r.chance(0.7) ? r.int(1, 3) : 0, material: r.pick([0, 1, 1, 1, 2, 3]), bones: r.int(2, 3),
  };
};

// ---------------------------------------------------------------- operations

/** Operation names per receiver; the tests' coverage checks require every three prototype member to be listed (or exempt with a reason). */
export const OP_NAMES = {
  m: ['clipAction', 'clipAction', 'clipAction', 'existingAction', 'stopAllAction', 'update', 'update', 'update', 'update', 'update', 'setTime', 'getRoot', 'uncacheClip', 'uncacheRoot', 'uncacheAction', '=timeScale', 'stats',
    '_isActiveAction', '_activateAction', '_deactivateAction', '_lendControlInterpolant', '_takeBackControlInterpolant', '_bindAction', '_addInactiveAction', '_removeInactiveAction', '_removeInactiveBindingsForAction',
    '_lendAction', '_takeBackAction', '_addInactiveBinding', '_removeInactiveBinding', '_lendBinding', '_takeBackBinding', '_initMemoryManager'],
  a: ['play', 'play', 'play', 'stop', 'reset', 'isRunning', 'isScheduled', 'startAt', 'setLoop', 'setLoop', 'setEffectiveWeight', 'getEffectiveWeight', 'fadeIn', 'fadeOut', 'crossFadeFrom', 'crossFadeTo', 'stopFading',
    'setEffectiveTimeScale', 'getEffectiveTimeScale', 'setDuration', 'syncWith', 'halt', 'warp', 'stopWarping', 'getMixer', 'getClip', 'getRoot', '=weight', '=timeScale', '=paused', '=enabled', '=clampWhenFinished',
    '=zeroSlopeAtStart', '=zeroSlopeAtEnd', '=time', '=blendMode', '_update', '_updateWeight', '_updateTimeScale', '_updateTime', '_setEndings', '_scheduleFading'],
  g: ['add', 'add', 'remove', 'remove', 'uncache', 'subscribe_', 'unsubscribe_', 'stats'],
  b: ['create', 'bind', 'bind', 'unbind', 'getValue', 'getValue', 'setValue', 'setValue', 'findNode', 'sanitizeNodeName', 'parseTrackName',
    '_getValue_unavailable', '_setValue_unavailable', '_getValue_direct', '_getValue_array', '_getValue_arrayElement', '_getValue_toArray',
    '_setValue_direct', '_setValue_direct_setNeedsUpdate', '_setValue_direct_setMatrixWorldNeedsUpdate', '_setValue_array', '_setValue_array_setNeedsUpdate', '_setValue_array_setMatrixWorldNeedsUpdate',
    '_setValue_arrayElement', '_setValue_arrayElement_setNeedsUpdate', '_setValue_arrayElement_setMatrixWorldNeedsUpdate', '_setValue_fromArray', '_setValue_fromArray_setNeedsUpdate',
    '_setValue_fromArray_setMatrixWorldNeedsUpdate', '_getValue_unbound', '_setValue_unbound'],
  p: ['create', 'fill', 'accumulate', 'accumulate', 'accumulateAdditive', 'apply', 'apply', 'saveOriginalState', 'restoreOriginalState',
    '_setAdditiveIdentityNumeric', '_setAdditiveIdentityQuaternion', '_setAdditiveIdentityOther', '_select', '_slerp', '_slerpAdditive', '_lerp', '_lerpAdditive'],
  w: ['render', 'render', 'readMatrices', 'pokePosition', 'pokeQuaternion', 'pokeScale', 'pokeVisible', 'pokeMaterial', 'pokeMorph', 'addNode', 'removeNode', 'rename'],
} as const;

const genOp = (r: Rng, hasGroup: boolean): Op => {
  const t = r.pick<Op['t']>(['m', 'm', 'm', 'm', 'm', 'm', 'm', 'a', 'a', 'a', 'a', 'a', 'a', 'w', 'w', 'b', 'p', 'g']);
  const names = OP_NAMES[t] as readonly string[];
  let m = t === 'm' && r.chance(0.45) ? 'update' : r.pick(names);
  // the internals of the memory manager are exercised too, but rarely: they can leave the caches in states only direct calls reach
  if (m.startsWith('_') && !/^_(update|setEndings|scheduleFading|getValue|setValue)/.test(m) && r.chance(0.85)) m = r.pick(names.filter((n) => !n.startsWith('_')));
  if (t === 'g' && !hasGroup) m = r.pick(['subscribe_', 'unsubscribe_', 'stats']);
  return { t, m, a: Array.from({ length: 6 }, () => r.int(0, 1000)) };
};

/** The sequence opens with actions for the clips, played, and a binding and a property mixer, so later operations have something to act on. */
const prefix = (r: Rng, clips: number): Op[] => [
  ...Array.from({ length: clips }, (_, i): Op => ({ t: 'm', m: 'clipAction', a: [i, 0, 0, r.pick([0, 0, 0, 2]), 0, 0] })),
  ...Array.from({ length: clips }, (_, i): Op => ({ t: 'a', m: r.pick(['play', 'play', 'play', 'fadeIn']), a: [r.int(0, 1000), 0, 0, 0, 0, i] })),
  { t: 'b', m: 'create', a: [r.int(0, 1000), 0, r.int(0, 1000), 0, 0, 0] },
  { t: 'p', m: 'create', a: [r.int(0, 1000), r.int(0, 1000), 0, 0, 0, 0] },
];

export const genRecipe = (r: Rng, options: { bound?: boolean; group?: boolean; ops?: number } = {}): Recipe => {
  const rootKind = options.bound ? 'Scene' : r.pick<RootKind>(['Object3D', 'Group', 'Scene']);
  const nodes: NodeRecipe[] = [{ ...genNode(r, 1), kind: rootKind === 'Scene' ? 'Group' : rootKind, name: 'root', parent: -1 }];
  for (let i = 1, n = r.int(2, 6); i <= n; i++) nodes.push(genNode(r, i));
  const clips = Array.from({ length: r.int(1, 3) }, (_, i) => genClip(r, nodes, i));
  const useGroup = options.group === true;
  const group = useGroup ? Array.from({ length: r.int(1, 3) }, () => r.int(1, nodes.length - 1)) : [];
  return { rootKind, nodes, clips, group, bound: options.bound === true, ops: [...prefix(r, clips.length), ...Array.from({ length: options.ops ?? 40 }, () => genOp(r, useGroup))] };
};

// ---------------------------------------------------------------- worlds

export interface World {
  lib: Any;
  recipe: Recipe;
  nodes: Any[];
  clips: Any[];
  mixer: Any;
  group: Any | null;
  actions: Any[];
  bindings: Any[];
  pmixers: Any[];
  events: string[];
  logs: string[];
  render: () => void;
  camera: Any;
}

/** The track name of `t` in world `w` (nodes by name, sanitized name, uuid, directory, or not at all). */
const trackName = (w: World, t: TrackRecipe): string => {
  const n = w.nodes[t.node];
  const head = { name: n.name, sanitized: w.lib.PropertyBinding.sanitizeNodeName(n.name), uuid: n.uuid, dir: `root/${n.name}`, none: '', missing: 'nope' }[t.ref];
  return `${head}.${t.path}`;
};

const buildTrack = (w: World, t: TrackRecipe): Any => {
  const l = w.lib;
  const track = new l[t.cls](trackName(w, t), t.times, t.values, t.interpolation);
  if (t.interpolation === 2303) {
    const size = track.getValueSize();
    const tangents = (offset: number) => Float32Array.from({ length: t.times.length * size * 2 }, (_, i) => (i % 2 === 0 ? t.times[Math.floor(i / (size * 2))]! + (t.tangents[i] ?? 0) * 0.3 + offset : (t.tangents[i] ?? 0) - 0.5));
    track.settings = { inTangents: tangents(-0.2), outTangents: tangents(0.2) };
  }
  return track;
};

const buildNode = (l: Any, r: NodeRecipe): Any => {
  let o: Any;
  if (r.kind === 'Mesh' || r.kind === 'SkinnedMesh') {
    const geometry = new l.BufferGeometry();
    geometry.setAttribute('position', new l.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0], 3));
    if (r.morphs > 0) {
      geometry.morphAttributes.position = Array.from({ length: r.morphs }, (_, i) => { const a = new l.Float32BufferAttribute([i, 0, 0, 0, i, 0, 0, 0, i], 3); a.name = MORPH_NAMES[i]; return a; });
    }
    let material: Any;
    if (r.material === 1) { material = new l.MeshStandardMaterial(); material.map = new l.Texture(); } else if (r.material === 2) {
      material = new l.MeshBasicMaterial();
      material.materials = [new l.MeshBasicMaterial(), new l.MeshBasicMaterial()];
    } else if (r.material === 3) material = [new l.MeshBasicMaterial(), new l.MeshStandardMaterial()];
    o = new l[r.kind](geometry, material);
  } else o = new l[r.kind]();
  o.name = r.name;
  o.position.set(...(r.pos as [number, number, number]));
  o.quaternion.set(...(r.quat as [number, number, number, number]));
  o.scale.set(...(r.scale as [number, number, number]));
  return o;
};

/** Builds the tree, clips, mixer (and group) of `recipe` with library `l`; random uuids come from `seed` so both libraries get equal ones. */
export const buildWorld = (l: Any, recipe: Recipe, seed: number): World => withSeededRandom(seed, () => quietly(() => {
  const nodes = recipe.nodes.map((n) => buildNode(l, n));
  recipe.nodes.forEach((n, i) => {
    if (i === 0) return;
    nodes[n.parent]!.add(nodes[i]);
    if (n.kind === 'SkinnedMesh') {
      const bones = Array.from({ length: n.bones }, (_, k) => { const b = new l.Bone(); b.name = BONE_NAMES[k]; b.position.set(k, 0, 0); return b; });
      bones.forEach((b, k) => (k === 0 ? nodes[i]!.add(b) : bones[k - 1]!.add(b)));
      nodes[i]!.bind(new l.Skeleton(bones));
    }
  });
  const root = recipe.rootKind === 'Scene' ? new l.Scene() : nodes[0]!;
  if (recipe.rootKind === 'Scene') { root.name = 'root'; for (const c of [...nodes[0]!.children]) root.add(c); nodes[0] = root; }
  const w = { lib: l, recipe, nodes, clips: [] as Any[], mixer: null as Any, group: null as Any, actions: [], bindings: [], pmixers: [], events: [], logs: [], render: () => {}, camera: null as Any } as World;
  w.clips = recipe.clips.map((c) => new l.AnimationClip(c.name, c.duration, c.tracks.map((t) => buildTrack(w, t)), c.blend));
  root.animations = w.clips;
  w.group = recipe.group.length > 0 ? new l.AnimationObjectGroup(...recipe.group.map((i) => nodes[i])) : null;
  w.mixer = new l.AnimationMixer(w.group ?? root);
  for (const type of ['loop', 'finished']) {
    w.mixer.addEventListener(type, (e: Any) => w.events.push(`${type} A${actionIndex(w, e.action)} ${e.target === w.mixer} ${e.loopDelta ?? e.direction}`));
  }
  w.camera = new l.PerspectiveCamera();
  w.render = () => {
    if (root.matrixWorldAutoUpdate === true) root.updateMatrixWorld();
    if (w.camera.parent === null && w.camera.matrixWorldAutoUpdate === true) w.camera.updateMatrixWorld();
  };
  return w;
}));

/** Makes `world` render through FrameCommit over fake engine memory (locus3d only; objects get bound to engine slots on the first render). */
export const bindWorld = (w: World): void => {
  const frames = new FrameCommit(fakeRuntime());
  const params = defaultFrameParams();
  w.render = () => frames.render(w.nodes[0], w.camera, params);
};

const actionIndex = (w: World, a: Any): number => {
  let i = w.actions.indexOf(a);
  if (i < 0) { i = w.actions.length; w.actions.push(a); }
  return i;
};

// ---------------------------------------------------------------- applying operations

const DT = [0, 0.016, 0.1, 0.25, 0.5, 1, 1.5, 3, -0.1, -0.5, -2, 1e-7, 7, 0.016];
const WEIGHTS = [0, 0.25, 0.5, 1, 2, -1, 0.3333, 1];
const DURATIONS = [0, 0.1, 0.5, 1, 2, 5, -1, 1];
const TIMES = [0, 0.3, 1, 2.5, -1, 100, NaN, 0.5];
const MODES = [2200, 2201, 2202, 2201, 2202, 2200, 9999, 2201];
const REPS = [0, 1, 2, 3, Infinity, 5, 1, 2];
const BLENDS = [undefined, undefined, 2500, 2501];
/** Index-picks from a table, wrapping around. */
export const pickOf = <T>(list: readonly T[], a: number): T => list[a % list.length]!;

/** Index-based references resolve against the world's current lists, so an operation means the same on both sides. */
const action = (w: World, i: number): Any => w.actions[i % w.actions.length];
const clipRef = (w: World, i: number): Any => {
  const n = w.clips.length;
  const k = i % (2 * n + 1);
  return k < n ? w.clips[k] : k < 2 * n ? w.clips[k - n].name : 'nope';
};
/** An optional root argument: the mixer's own, a node, the group, or the root. */
const rootRef = (w: World, i: number, j: number): Any => {
  switch (i % 4) {
    case 0: return undefined;
    case 1: return w.nodes[j % w.nodes.length];
    case 2: return w.group ?? w.nodes[0];
    default: return w.nodes[0];
  }
};
const node = (w: World, i: number): Any => w.nodes[i % w.nodes.length];

const norm = (w: World, v: Any): unknown => {
  if (v === undefined || v === null || typeof v === 'boolean' || typeof v === 'string') return v;
  if (typeof v === 'number') return Object.is(v, -0) ? '-0' : Number.isNaN(v) ? 'NaN' : v;
  if (v === w.mixer) return 'MIXER';
  if (v === w.group) return 'GROUP';
  const n = w.nodes.indexOf(v);
  if (n >= 0) return `N${n}`;
  const c = w.clips.indexOf(v);
  if (c >= 0) return `C${c}`;
  if (v.constructor?.name === 'AnimationAction') return `A${actionIndex(w, v)}`;
  const b = w.bindings.indexOf(v);
  if (b >= 0) return `B${b}`;
  const p = w.pmixers.indexOf(v);
  if (p >= 0) return `P${p}`;
  if (Array.isArray(v) || ArrayBuffer.isView(v)) return Array.from(v as ArrayLike<Any>, (x) => norm(w, x));
  if (typeof v === 'object' && v.constructor === Object) return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, norm(w, x)]));
  return `[${v.constructor?.name}]`;
};

const pickBinding = (w: World, i: number): Any => w.bindings[i % w.bindings.length];
const pickPMixer = (w: World, i: number): Any => w.pmixers[i % w.pmixers.length];

/** All track names of the recipe's clips plus a few hand-written ones that hit every parse and bind branch. */
const trackNames = (w: World): string[] => {
  const names = w.recipe.clips.flatMap((c) => c.tracks.map((t) => trackName(w, t)));
  const n = w.nodes[w.nodes.length - 1];
  return [...names, '.position', `${n.name}.position[x]`, '.material.opacity', 'x.bones[b0].position', '.map.offset', `${n.uuid}.scale`, 'a/b:c.visible', '.position[', 'bad', '.', ''];
};

/** A random value buffer for a binding or property mixer: numbers, plus the string/bool kinds in a plain array. */
const bufferOf = (a: number[], size: number, mixed = false): Float64Array | unknown[] => (mixed && a[3]! % 5 === 0 ? Array.from({ length: size }, (_, i) => (a[i % 6]! % 3 === 0 ? 'x' : a[i % 6]! % 3 === 1 )) : Float64Array.from({ length: size }, (_, i) => (a[i % 6]! % 17) / 4 - 2));

/** The mixer operations: [name]: (world, args) => result. `=name` assigns. */
const M: Record<string, (w: World, a: number[]) => Any> = {
  clipAction: (w, a) => w.mixer.clipAction(clipRef(w, a[0]!), rootRef(w, a[1]!, a[2]!), pickOf(BLENDS, a[3]!)),
  existingAction: (w, a) => w.mixer.existingAction(clipRef(w, a[0]!), rootRef(w, a[1]!, a[2]!)),
  stopAllAction: (w) => w.mixer.stopAllAction(),
  update: (w, a) => w.mixer.update(pickOf(DT, a[0]!)),
  setTime: (w, a) => w.mixer.setTime(pickOf(TIMES, a[0]!)),
  getRoot: (w) => w.mixer.getRoot(),
  uncacheClip: (w, a) => w.mixer.uncacheClip(w.clips[a[0]! % w.clips.length]),
  uncacheRoot: (w, a) => w.mixer.uncacheRoot(rootRef(w, a[0]! % 3 + 1, a[1]!)),
  uncacheAction: (w, a) => w.mixer.uncacheAction(clipRef(w, a[0]!), rootRef(w, a[1]!, a[2]!)),
  '=timeScale': (w, a) => { w.mixer.timeScale = pickOf([1, 0, 2, -1, 0.5], a[0]!); },
  stats: (w) => [w.mixer.stats.actions.total, w.mixer.stats.actions.inUse, w.mixer.stats.bindings.total, w.mixer.stats.bindings.inUse, w.mixer.stats.controlInterpolants.total, w.mixer.stats.controlInterpolants.inUse],
  _isActiveAction: (w, a) => w.mixer._isActiveAction(action(w, a[0]!)),
  _activateAction: (w, a) => w.mixer._activateAction(action(w, a[0]!)),
  _deactivateAction: (w, a) => w.mixer._deactivateAction(action(w, a[0]!)),
  _lendControlInterpolant: (w) => { const i = w.mixer._lendControlInterpolant(); return [i.__cacheIndex, Array.from(i.parameterPositions), Array.from(i.sampleValues)]; },
  _takeBackControlInterpolant: (w, a) => w.mixer._takeBackControlInterpolant(w.mixer._controlInterpolants[a[0]! % Math.max(1, w.mixer._controlInterpolants.length)]),
  _bindAction: (w, a) => w.mixer._bindAction(action(w, a[0]!), a[1]! % 2 === 0 ? undefined : action(w, a[2]!)),
  _addInactiveAction: (w, a) => { const x = action(w, a[0]!); return w.mixer._addInactiveAction(x, x._clip.uuid, (x._localRoot || w.mixer._root).uuid); },
  _removeInactiveAction: (w, a) => w.mixer._removeInactiveAction(action(w, a[0]!)),
  _removeInactiveBindingsForAction: (w, a) => w.mixer._removeInactiveBindingsForAction(action(w, a[0]!)),
  _lendAction: (w, a) => w.mixer._lendAction(action(w, a[0]!)),
  _takeBackAction: (w, a) => w.mixer._takeBackAction(action(w, a[0]!)),
  _addInactiveBinding: (w, a) => { const x = action(w, a[0]!); return w.mixer._addInactiveBinding(x._propertyBindings[a[1]! % x._propertyBindings.length], (x._localRoot || w.mixer._root).uuid, 'track'); },
  _removeInactiveBinding: (w, a) => w.mixer._removeInactiveBinding(w.mixer._bindings[a[0]! % w.mixer._bindings.length]),
  _lendBinding: (w, a) => w.mixer._lendBinding(w.mixer._bindings[a[0]! % w.mixer._bindings.length]),
  _takeBackBinding: (w, a) => w.mixer._takeBackBinding(w.mixer._bindings[a[0]! % w.mixer._bindings.length]),
  _initMemoryManager: (w, a) => (a[0]! % 8 === 0 ? w.mixer._initMemoryManager() : undefined),
};

const A: Record<string, (w: World, x: Any, a: number[]) => Any> = {
  play: (_w, x) => x.play(), stop: (_w, x) => x.stop(), reset: (_w, x) => x.reset(), isRunning: (_w, x) => x.isRunning(), isScheduled: (_w, x) => x.isScheduled(),
  startAt: (w, x, a) => x.startAt(w.mixer.time + pickOf(DT, a[0]!)), setLoop: (_w, x, a) => x.setLoop(pickOf(MODES, a[0]!), pickOf(REPS, a[1]!)),
  setEffectiveWeight: (_w, x, a) => x.setEffectiveWeight(pickOf(WEIGHTS, a[0]!)), getEffectiveWeight: (_w, x) => x.getEffectiveWeight(),
  fadeIn: (_w, x, a) => x.fadeIn(pickOf(DURATIONS, a[0]!)), fadeOut: (_w, x, a) => x.fadeOut(pickOf(DURATIONS, a[0]!)),
  crossFadeFrom: (w, x, a) => x.crossFadeFrom(action(w, a[0]!), pickOf(DURATIONS, a[1]!), a[2]! % 2 === 0), crossFadeTo: (w, x, a) => x.crossFadeTo(action(w, a[0]!), pickOf(DURATIONS, a[1]!), a[2]! % 2 === 0),
  stopFading: (_w, x) => x.stopFading(), setEffectiveTimeScale: (_w, x, a) => x.setEffectiveTimeScale(pickOf([1, 0, 2, -1, 0.5, -0.5], a[0]!)), getEffectiveTimeScale: (_w, x) => x.getEffectiveTimeScale(),
  setDuration: (_w, x, a) => x.setDuration(pickOf(DURATIONS, a[0]!)), syncWith: (w, x, a) => x.syncWith(action(w, a[0]!)), halt: (_w, x, a) => x.halt(pickOf(DURATIONS, a[0]!)),
  warp: (_w, x, a) => x.warp(pickOf([1, 0, 2, -1, 0.5], a[0]!), pickOf([1, 0, 2, -1, 0.5], a[1]!), pickOf(DURATIONS, a[2]!)), stopWarping: (_w, x) => x.stopWarping(),
  getMixer: (_w, x) => x.getMixer(), getClip: (_w, x) => x.getClip(), getRoot: (_w, x) => x.getRoot(),
  '=weight': (_w, x, a) => { x.weight = pickOf(WEIGHTS, a[0]!); }, '=timeScale': (_w, x, a) => { x.timeScale = pickOf([1, 0, 2, -1, 0.5, -0.5], a[0]!); },
  '=paused': (_w, x, a) => { x.paused = a[0]! % 2 === 0; }, '=enabled': (_w, x, a) => { x.enabled = a[0]! % 4 !== 0; }, '=clampWhenFinished': (_w, x, a) => { x.clampWhenFinished = a[0]! % 2 === 0; },
  '=zeroSlopeAtStart': (_w, x, a) => { x.zeroSlopeAtStart = a[0]! % 2 === 0; }, '=zeroSlopeAtEnd': (_w, x, a) => { x.zeroSlopeAtEnd = a[0]! % 2 === 0; },
  '=time': (_w, x, a) => { x.time = pickOf(TIMES, a[0]!); }, '=blendMode': (_w, x, a) => { x.blendMode = a[0]! % 2 === 0 ? 2500 : 2501; },
  _update: (w, x, a) => x._update(w.mixer.time + pickOf(DT, a[0]!), pickOf(DT, a[1]!), Math.sign(pickOf(DT, a[1]!)), a[2]! % 2),
  _updateWeight: (_w, x, a) => x._updateWeight(pickOf(TIMES, a[0]!)), _updateTimeScale: (_w, x, a) => x._updateTimeScale(pickOf(TIMES, a[0]!)),
  _updateTime: (_w, x, a) => x._updateTime(pickOf(DT, a[0]!)), _setEndings: (_w, x, a) => x._setEndings(a[0]! % 2 === 0, a[1]! % 2 === 0, a[2]! % 2 === 0),
  _scheduleFading: (_w, x, a) => x._scheduleFading(pickOf(DURATIONS, a[0]!), pickOf(WEIGHTS, a[1]!), pickOf(WEIGHTS, a[2]!)),
};

const G: Record<string, (w: World, a: number[]) => Any> = {
  add: (w, a) => w.group.add(node(w, a[0]!), ...(a[1]! % 2 === 0 ? [node(w, a[2]!)] : [])),
  remove: (w, a) => w.group.remove(node(w, a[0]!), ...(a[1]! % 2 === 0 ? [node(w, a[2]!)] : [])),
  uncache: (w, a) => w.group.uncache(node(w, a[0]!), ...(a[1]! % 2 === 0 ? [node(w, a[2]!)] : [])),
  subscribe_: (w, a) => { const p = pickOf(trackNames(w), a[0]!); const r = w.group.subscribe_(p, w.lib.PropertyBinding.parseTrackName(p)); return r.length; },
  unsubscribe_: (w, a) => w.group.unsubscribe_(pickOf(trackNames(w), a[0]!)),
  stats: (w) => [w.group.stats.objects.total, w.group.stats.objects.inUse, w.group.stats.bindingsPerObject, w.group.nCachedObjects_],
};

const B: Record<string, (w: World, a: number[]) => Any> = {
  create: (w, a) => { const b = w.lib.PropertyBinding.create(rootRef(w, a[1]! % 3 === 0 ? 0 : a[1]!, a[2]!) ?? w.group ?? w.nodes[0], pickOf(trackNames(w), a[0]!)); w.bindings.push(b); return b; },
  bind: (w, a) => pickBinding(w, a[0]!).bind(),
  unbind: (w, a) => pickBinding(w, a[0]!).unbind(),
  getValue: (w, a) => { const buf = bufferOf(a, 4); pickBinding(w, a[0]!).getValue(buf, a[1]! % 2); return buf; },
  setValue: (w, a) => pickBinding(w, a[0]!).setValue(bufferOf(a, 6), a[1]! % 3),
  findNode: (w, a) => w.lib.PropertyBinding.findNode(rootRef(w, a[0]!, a[1]!) ?? w.nodes[0], pickOf([...w.nodes.map((n) => n.name), ...w.nodes.map((n) => n.uuid), '', '.', -1, 'nope', 'material', undefined], a[2]!) as string),
  sanitizeNodeName: (w, a) => w.lib.PropertyBinding.sanitizeNodeName(pickOf([...w.nodes.map((n) => n.name), 'a b\tc', '[.:/]', 'x.y/z'], a[0]!)),
  parseTrackName: (w, a) => w.lib.PropertyBinding.parseTrackName(pickOf(trackNames(w), a[0]!)),
};
for (const name of OP_NAMES.b.filter((n) => /^_(get|set)Value_/.test(n))) {
  B[name] = (w, a) => { const b = pickBinding(w, a[0]!); if (a[2]! % 5 !== 0 && !name.endsWith('unbound')) b.bind(); 
    // an entire-array accessor on a property that is no array can loop forever in three itself (an unbounded `length`)
    if (/^_(get|set)Value_array(_|$)/.test(name) && !Array.isArray(b.resolvedProperty)) return 'skipped';
    const buf = bufferOf(a, 6); b[name](buf, a[1]! % 3); return buf; };
}

const PM_TYPES: [string, number, string][] = [['number', 1, 'position[x]'], ['vector', 3, 'position'], ['quaternion', 4, 'quaternion'], ['color', 3, 'material.color'], ['bool', 1, 'visible'], ['string', 1, 'name'], ['number', 1, 'scale[z]'], ['quaternion', 4, 'bones[b1].quaternion']];

const P: Record<string, (w: World, a: number[]) => Any> = {
  create: (w, a) => {
    const [type, size, path] = PM_TYPES[a[0]! % PM_TYPES.length]!;
    const n = node(w, a[1]!);
    const binding = w.lib.PropertyBinding.create(w.lib.PropertyBinding.sanitizeNodeName(n.name) === '' ? w.nodes[0] : n, `.${path}`);
    const pm = new w.lib.PropertyMixer(binding, type, size);
    w.pmixers.push(pm);
    return pm;
  },
  fill: (w, a) => { const pm = pickPMixer(w, a[0]!); const buf = bufferOf(a, pm.valueSize * 2, true); for (let i = 0; i < pm.valueSize; i++) pm.buffer[i] = Array.isArray(pm.buffer) ? (buf as unknown[])[i] : (buf as Float64Array)[i] ?? 0; return pm.buffer; },
  accumulate: (w, a) => pickPMixer(w, a[0]!).accumulate(a[1]! % 2, pickOf(WEIGHTS, a[2]!)),
  accumulateAdditive: (w, a) => pickPMixer(w, a[0]!).accumulateAdditive(pickOf(WEIGHTS, a[1]!)),
  apply: (w, a) => pickPMixer(w, a[0]!).apply(a[1]! % 2),
  saveOriginalState: (w, a) => pickPMixer(w, a[0]!).saveOriginalState(),
  restoreOriginalState: (w, a) => pickPMixer(w, a[0]!).restoreOriginalState(),
  _setAdditiveIdentityNumeric: (w, a) => pickPMixer(w, a[0]!)._setAdditiveIdentityNumeric(),
  _setAdditiveIdentityQuaternion: (w, a) => pickPMixer(w, a[0]!)._setAdditiveIdentityQuaternion(),
  _setAdditiveIdentityOther: (w, a) => pickPMixer(w, a[0]!)._setAdditiveIdentityOther(),
  _select: (w, a) => { const pm = pickPMixer(w, a[0]!); pm._select(pm.buffer, a[1]! % 3 * pm.valueSize, a[2]! % 3 * pm.valueSize, pickOf(WEIGHTS, a[3]!), pm.valueSize); },
  _slerp: (w, a) => { const pm = pickPMixer(w, a[0]!); pm._slerp(pm.buffer, a[1]! % 3 * pm.valueSize, a[2]! % 3 * pm.valueSize, pickOf(WEIGHTS, a[3]!), pm.valueSize); },
  _slerpAdditive: (w, a) => { const pm = pickPMixer(w, a[0]!); pm._slerpAdditive(pm.buffer, a[1]! % 3 * pm.valueSize, a[2]! % 3 * pm.valueSize, pickOf(WEIGHTS, a[3]!), pm.valueSize); },
  _lerp: (w, a) => { const pm = pickPMixer(w, a[0]!); pm._lerp(pm.buffer, a[1]! % 3 * pm.valueSize, a[2]! % 3 * pm.valueSize, pickOf(WEIGHTS, a[3]!), pm.valueSize); },
  _lerpAdditive: (w, a) => { const pm = pickPMixer(w, a[0]!); pm._lerpAdditive(pm.buffer, a[1]! % 3 * pm.valueSize, a[2]! % 3 * pm.valueSize, pickOf(WEIGHTS, a[3]!), pm.valueSize); },
};

const W: Record<string, (w: World, a: number[]) => Any> = {
  render: (w) => w.render(),
  readMatrices: (w) => w.nodes.map((n) => [Array.from(n.matrix.elements), Array.from(n.matrixWorld.elements)]),
  pokePosition: (w, a) => node(w, a[0]!).position.set(pickOf(DT, a[1]!), pickOf(DT, a[2]!), pickOf(TIMES, a[3]!)),
  pokeQuaternion: (w, a) => node(w, a[0]!).quaternion.set(0, Math.sin(a[1]! / 100), 0, Math.cos(a[1]! / 100)),
  pokeScale: (w, a) => node(w, a[0]!).scale.setScalar(pickOf(WEIGHTS, a[1]!) + 1.5),
  pokeVisible: (w, a) => { node(w, a[0]!).visible = a[1]! % 2 === 0; },
  pokeMaterial: (w, a) => { const m = node(w, a[0]!).material; const x = Array.isArray(m) ? m[0] : m; if (x) x.opacity = pickOf(WEIGHTS, a[1]!); },
  pokeMorph: (w, a) => { const i = node(w, a[0]!).morphTargetInfluences; if (i && i.length > 0) i[a[1]! % i.length] = pickOf(WEIGHTS, a[2]!); },
  addNode: (w, a) => {
    const n = node(w, a[0]!);
    const p = node(w, a[1]!);
    let cycle = false; // three does not guard against a node becoming its own ancestor
    for (let o = p; o !== null; o = o.parent) cycle ||= o === n;
    if (n !== w.nodes[0] && !cycle) p.add(n);
  },
  removeNode: (w, a) => { const n = node(w, a[0]!); if (n !== w.nodes[0]) n.removeFromParent(); },
  rename: (w, a) => { node(w, a[0]!).name = pickOf(NODE_NAMES, a[1]!); },
};

const TABLES = { m: M, a: A, g: G, b: B, p: P, w: W } as const;

/** Runs `op` on `w`: its normalized result, or `throws: <error>`. Actions are numbered in order of first appearance. */
export const applyOp = (w: World, op: Op, seed: number): unknown => {
  const warns: unknown[] = [];
  const { warn, error } = console;
  console.warn = (...x: unknown[]) => { warns.push(['warn', String(x[0])]); };
  console.error = (...x: unknown[]) => { warns.push(['error', String(x[0])]); };
  let result: unknown;
  try {
    result = withSeededRandom(seed, () => {
      if (op.t === 'a') {
        if (w.actions.length === 0) return 'no-action';
        return norm(w, A[op.m]!(w, action(w, op.a[5]!), op.a));
      }
      if (op.t === 'b' && op.m !== 'create' && w.bindings.length === 0 && !['findNode', 'sanitizeNodeName', 'parseTrackName'].includes(op.m)) return 'no-binding';
      if (op.t === 'p' && op.m !== 'create' && w.pmixers.length === 0) return 'no-pmixer';
      if (op.t === 'm' && /^_(activate|deactivate|isActive|lendAction|takeBackAction|bindAction|addInactiveAction|removeInactive(Action|BindingsForAction))/.test(op.m) && w.actions.length === 0) return 'no-action';
      if (op.t === 'm' && /^_(addInactiveBinding)/.test(op.m) && w.actions.length === 0) return 'no-action';
      if (op.t === 'm' && /^_(removeInactiveBinding|lendBinding|takeBackBinding)$/.test(op.m) && w.mixer._bindings.length === 0) return 'no-binding';
      if (op.t === 'g' && w.group === null) return 'no-group';
      if (op.t === 'm' && op.m === 'clipAction') {
        const a = M.clipAction!(w, op.a);
        if (a !== null && a !== undefined) actionIndex(w, a);
        return norm(w, a);
      }
      return norm(w, TABLES[op.t][op.m]!(w, op.a));
    });
  } catch (e) { result = `throws: ${e instanceof Error ? `${e.name}: ${e.message}` : String(e)}`; } finally { console.warn = warn; console.error = error; }
  return [result, op.m === 'render' ? [] : warns]; // locus3d's renderer warns about materials and objects it cannot draw yet
};

// ---------------------------------------------------------------- observable state

const num = (v: unknown): unknown => (typeof v === 'number' ? (Object.is(v, -0) ? '-0' : Number.isNaN(v) ? 'NaN' : v) : v);
const list = (v: ArrayLike<unknown> | null | undefined): unknown => (v === null || v === undefined ? v : Array.from(v, num));
const vec = (v: Any, keys: string): unknown[] => [...keys].map((k) => num(v[k]));

const materialView = (m: Any): unknown => {
  if (m === undefined || m === null) return m;
  if (Array.isArray(m)) return m.map(materialView);
  return [num(m.opacity), vec(m.color, 'rgb'), num(m.roughness), m.visible, m.name, m.version, m.map ? [vec(m.map.offset, 'xy'), num(m.map.rotation)] : null, Array.isArray(m.materials) ? m.materials.map(materialView) : null];
};

const nodeView = (w: World, n: Any): unknown => [
  n.name, n.visible, n.matrixWorldNeedsUpdate, vec(n.position, 'xyz'), vec(n.quaternion, 'xyzw'), vec(n.scale, 'xyz'), list(n.morphTargetInfluences), materialView(n.material),
  n.parent === null ? -1 : w.nodes.indexOf(n.parent), n.children.length,
];

const interpolantView = (i: Any): unknown => (i === null ? null : [i.__cacheIndex, list(i.parameterPositions), list(i.sampleValues)]);

const pmixerView = (w: World, p: Any): unknown => [
  p.useCount, p.referenceCount, num(p.cumulativeWeight), num(p.cumulativeWeightAdditive), p._cacheIndex, list(p.buffer), Object.keys(p.binding).join(), p.valueSize,
  w.nodes.indexOf(p.binding.node) , p.binding.path,
];

const actionView = (w: World, a: Any): unknown => [
  w.clips.indexOf(a._clip), a._localRoot === null ? null : w.nodes.indexOf(a._localRoot), a.blendMode, a._cacheIndex, a._byClipCacheIndex, a.loop, a._loopCount, num(a._startTime), num(a.time), num(a.timeScale), num(a._effectiveTimeScale),
  num(a.weight), num(a._effectiveWeight), num(a.repetitions), a.paused, a.enabled, a.clampWhenFinished, a.zeroSlopeAtStart, a.zeroSlopeAtEnd, num(a._restoreTimeScale),
  interpolantView(a._timeScaleInterpolant), interpolantView(a._weightInterpolant), [a._interpolantSettings.endingStart, a._interpolantSettings.endingEnd], Object.keys(a).join(),
  a._interpolants.map((i: Any) => [i.settings === a._interpolantSettings, list(i.resultBuffer), i._cachedIndex]), a._propertyBindings.map((p: Any) => (p === undefined ? p : w.mixer._bindings.indexOf(p))),
];

/** Everything observable about a world: the animated properties of every node, the mixer's caches and counters, standalone bindings and mixers. */
export const worldView = (w: World): unknown => {
  const m = w.mixer;
  const uuidIndex = (u: string): unknown => { const i = w.nodes.findIndex((n) => n.uuid === u); return i >= 0 ? `N${i}` : u === w.group?.uuid ? 'GROUP' : 'other'; };
  return {
    nodes: w.nodes.map((n) => nodeView(w, n)),
    mixer: [num(m.time), num(m.timeScale), m._accuIndex, m._nActiveActions, m._nActiveBindings, m._nActiveControlInterpolants, Object.keys(m).join(), m._actions.map((a: Any) => w.actions.indexOf(a)),
      Object.entries(m._actionsByClip).map(([clip, e]: [string, Any]) => [w.clips.findIndex((c) => c.uuid === clip) >= 0 ? w.clips.findIndex((c) => c.uuid === clip) : clip, e.knownActions.map((a: Any) => w.actions.indexOf(a)), Object.entries(e.actionByRoot).map(([root, a]) => [uuidIndex(root), w.actions.indexOf(a as Any)])]),
      m._bindings.map((p: Any) => pmixerView(w, p)), Object.entries(m._bindingsByRootAndName).map(([root, byName]: [string, Any]) => [uuidIndex(root), Object.keys(byName)]),
      m._controlInterpolants.map(interpolantView), [m.stats.actions.total, m.stats.actions.inUse, m.stats.bindings.total, m.stats.bindings.inUse, m.stats.controlInterpolants.total, m.stats.controlInterpolants.inUse]],
    actions: w.actions.map((a) => actionView(w, a)),
    group: w.group === null ? null : [w.group.nCachedObjects_, w.group._objects.map((o: Any) => w.nodes.indexOf(o)), Object.entries(w.group._indicesByUUID).map(([u, i]) => [uuidIndex(u), i]), w.group._paths, w.group._bindings.map((b: Any[]) => b.map((x) => (x === undefined ? x : [x.path, w.nodes.indexOf(x.node), w.nodes.indexOf(x.rootNode)]))),
      Object.entries(w.group._bindingsIndicesByPath), Object.keys(w.group).join(), [w.group.stats.objects.total, w.group.stats.objects.inUse, w.group.stats.bindingsPerObject]],
    bindings: w.bindings.map((b) => [b.path, b.node === undefined ? undefined : w.nodes.indexOf(b.node), Object.keys(b).join(), num(b.propertyIndex), b.propertyName, typeof b.getValue === 'function' ? b.getValue.name : '', typeof b.setValue === 'function' ? b.setValue.name : '']),
    pmixers: w.pmixers.map((p) => pmixerView(w, p)),
    events: w.events,
  };
};

/** The first difference between two worlds' views, or undefined. */
export const compareWorlds = (a: World, b: World): string | undefined => firstDiff(worldView(a), worldView(b));

/** Plays `recipe` on real three and locus3d; returns the first mismatch description or undefined. */
export const playRecipe = (recipe: Recipe, seed: number): string | undefined => {
  const real = buildWorld(REAL, recipe, seed);
  const mine = buildWorld(LOCUS, recipe, seed);
  if (recipe.bound) bindWorld(mine);
  let d = compareWorlds(real, mine);
  if (d) return `initial: ${d}`;
  for (let i = 0; i < recipe.ops.length; i++) {
    const op = recipe.ops[i]!;
    const opSeed = seed * 131 + i;
    const a = applyOp(real, op, opSeed);
    const b = applyOp(mine, op, opSeed);
    d = firstDiff(a, b) ?? compareWorlds(real, mine);
    if (d) return `op ${i} ${op.t}.${op.m}(${op.a.join(',')}): ${d} (results ${JSON.stringify(a)} vs ${JSON.stringify(b)})`;
  }
  return undefined;
};
