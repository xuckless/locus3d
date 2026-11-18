// Differential tests for AudioListener, Audio, PositionalAudio and AudioAnalyser vs three@0.187.0 over the recording FakeAudioContext (fake-dom.ts):
// random operation sequences (play/pause/stop/offset/loop/detune/playbackRate/filters/sources, listener and panner param paths for the modern and the
// legacy API, matrix updates through scene.updateMatrixWorld or the deferred render hook) must leave identical call logs, results, warnings and state.
import { describe, expect, it } from 'vitest';
import { LOCUS, REAL, Rng, coverage, firstDiff, surface, withSeededRandom, quietly } from './diff-harness.ts';
import { FakeAudioContext } from './fake-dom.ts';
import type { FakeAudioOptions } from './fake-dom.ts';
import './object-fixtures.ts';
import { pickOf } from './anim-fixtures.ts';
import { FrameCommit, defaultFrameParams } from '../../js/src/renderers/frame-commit.ts';
import { fakeRuntime } from '../runtime/unit/fake-runtime.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any -- both libraries' objects are driven through one untyped surface

interface Op { t: 'l' | 'a' | 'p' | 'n' | 'w'; m: string; a: number[] }
interface Recipe { options: FakeAudioOptions; audios: ('Audio' | 'PositionalAudio')[]; parents: number[]; bound: boolean; ops: Op[] }

/** Operation names per receiver (listener, any audio, positional audio, analyser, world); `coverage` checks them against three's prototypes. */
const NAMES = {
  l: ['getInput', 'removeFilter', 'getFilter', 'setFilter', 'getMasterVolume', 'setMasterVolume'],
  a: ['getOutput', 'setNodeSource', 'setMediaElementSource', 'setMediaStreamSource', 'setBuffer', 'play', 'play', 'pause', 'stop', 'connect', 'disconnect', 'getFilters', 'setFilters', 'setDetune', 'getDetune', 'getFilter', 'setFilter',
    'setPlaybackRate', 'getPlaybackRate', 'onEnded', 'getLoop', 'setLoop', 'setLoopStart', 'setLoopEnd', 'getVolume', 'setVolume', 'copy', 'clone', '=autoplay', '=offset', '=duration'],
  p: ['getRefDistance', 'setRefDistance', 'getRolloffFactor', 'setRolloffFactor', 'getDistanceModel', 'setDistanceModel', 'getMaxDistance', 'setMaxDistance', 'setDirectionalCone'],
  n: ['create', 'getFrequencyData', 'getAverageFrequency'],
  w: ['advance', 'advance', 'endSource', 'poke', 'poke', 'update', 'update', 'updateListener', 'updateAudio'],
} as const;
const names = (t: keyof typeof NAMES): string[] => NAMES[t].map((n) => n.replace(/^=/, ''));

const genRecipe = (r: Rng, bound: boolean): Recipe => {
  const n = r.int(1, 3);
  const audios = Array.from({ length: n }, () => r.pick<'Audio' | 'PositionalAudio'>(['Audio', 'PositionalAudio', 'PositionalAudio']));
  const types: Op['t'][] = ['a', 'a', 'a', 'a', 'a', 'a', 'l', 'p', 'n', 'w', 'w', 'w'];
  const ops: Op[] = [];
  for (let i = 0; i < 40; i++) {
    // start with a buffer and a play so the rest has something to act on
    if (i < 2 * n) { ops.push({ t: 'a', m: i < n ? 'setBuffer' : 'play', a: [1, 0, 0, 0, 0, i % n] }); continue; }
    const t = r.pick(types);
    ops.push({ t, m: r.pick(NAMES[t] as readonly string[]), a: Array.from({ length: 6 }, () => r.int(0, 1000)) });
  }
  return {
    options: { legacyListener: r.chance(0.3), legacyPanner: r.chance(0.3) }, audios,
    parents: audios.map(() => r.int(0, 2)), bound, ops,
  };
};

interface World { lib: Any; ctx: FakeAudioContext; scene: Any; nodes: Any[]; listener: Any; audios: Any[]; analysers: Any[]; filters: Any[]; sources: Any[]; render: () => void }

const DT = [0, 0.016, 0.1, 0.5, 1, 2.5, -0.1];
const BUFFERS = [{ id: 'bufA', duration: 2, length: 88200 }, { id: 'bufB', duration: 0.5, length: 22050 }];

const buildWorld = (lib: Any, recipe: Recipe, seed: number): World => withSeededRandom(seed, () => quietly(() => {
  const ctx = new FakeAudioContext(recipe.options);
  lib.AudioContext.setContext(ctx);
  const scene = new lib.Scene();
  const nodes = [scene, new lib.Object3D(), new lib.Object3D(), new lib.Object3D()];
  nodes.slice(1).forEach((n: Any, i: number) => (i === 2 ? nodes[1]! : scene).add(n));
  const listener = new lib.AudioListener();
  nodes[1]!.add(listener);
  const audios = recipe.audios.map((cls, i) => { const a = new lib[cls](listener); nodes[recipe.parents[i]! + 1]!.add(a); return a; });
  const camera = new lib.PerspectiveCamera();
  const w: World = { lib, ctx, scene, nodes, listener, audios, analysers: [], filters: [ctx.createBiquadFilter(), ctx.createBiquadFilter(), ctx.createBiquadFilter()], sources: [{ id: 'node0' }, ctx.createGain()], render: () => {} };
  w.render = () => { scene.updateMatrixWorld(); if (camera.parent === null) camera.updateMatrixWorld(); };
  return w;
}));

const bindWorld = (w: World): void => {
  const frames = new FrameCommit(fakeRuntime());
  const params = defaultFrameParams();
  const camera = new w.lib.PerspectiveCamera();
  // FrameCommit.render runs the audio update hooks after it deferred the scene's update (core/update-hooks.ts)
  w.render = () => { frames.render(w.scene, camera, params); };
};

const norm = (w: World, v: Any): unknown => {
  if (v === undefined || v === null || typeof v === 'boolean' || typeof v === 'string') return v;
  if (typeof v === 'number') return Object.is(v, -0) ? '-0' : Number.isNaN(v) ? 'NaN' : v;
  if (v === w.listener) return 'LISTENER';
  const i = w.audios.indexOf(v);
  if (i >= 0) return `AUDIO${i}`;
  const j = w.analysers.indexOf(v);
  if (j >= 0) return `ANALYSER${j}`;
  if (Array.isArray(v) || ArrayBuffer.isView(v)) return Array.from(v as ArrayLike<Any>, (x) => norm(w, x));
  if (typeof v === 'object' && typeof v.id === 'string') return `#${v.id}`;
  return `[${v.constructor?.name}]`;
};

const audioAt = (w: World, i: number): Any => w.audios[i % w.audios.length];
const positional = (w: World, i: number): Any => { const a = audioAt(w, i); return a.panner === undefined ? undefined : a; };
const filterList = (w: World, a: number[]): Any[] | undefined => (a[1]! % 4 === 0 ? undefined : w.filters.slice(0, a[1]! % 4));
const source = (w: World, a: number): Any => (a % 3 === 0 ? w.sources[0] : w.sources[1]);

const L: Record<string, (w: World, a: number[]) => Any> = {
  getInput: (w) => w.listener.getInput(), removeFilter: (w) => w.listener.removeFilter(), getFilter: (w) => w.listener.getFilter(),
  setFilter: (w, a) => w.listener.setFilter(w.filters[a[0]! % 3]), getMasterVolume: (w) => w.listener.getMasterVolume(), setMasterVolume: (w, a) => w.listener.setMasterVolume(pickOf([0, 0.5, 1, 2, -1], a[0]!)),
};
const A: Record<string, (w: World, x: Any, a: number[]) => Any> = {
  getOutput: (_w, x) => x.getOutput(), setNodeSource: (w, x, a) => x.setNodeSource(source(w, a[0]!)), setMediaElementSource: (_w, x) => x.setMediaElementSource({ id: 'element' }),
  setMediaStreamSource: (_w, x) => x.setMediaStreamSource({ id: 'stream' }), setBuffer: (_w, x, a) => x.setBuffer(pickOf(BUFFERS, a[0]!)),
  play: (_w, x, a) => x.play(pickOf(DT, a[0]!)), pause: (_w, x) => x.pause(), stop: (_w, x, a) => x.stop(pickOf(DT, a[0]!)), connect: (_w, x) => x.connect(), disconnect: (_w, x) => x.disconnect(),
  getFilters: (_w, x) => x.getFilters(), setFilters: (w, x, a) => x.setFilters(filterList(w, a)), setDetune: (_w, x, a) => x.setDetune(pickOf([0, 100, -1200, 5.5], a[0]!)), getDetune: (_w, x) => x.getDetune(),
  getFilter: (_w, x) => x.getFilter(), setFilter: (w, x, a) => x.setFilter(a[0]! % 3 === 0 ? undefined : w.filters[a[0]! % 3]), setPlaybackRate: (_w, x, a) => x.setPlaybackRate(pickOf([1, 0.5, 2, undefined, 0], a[0]!)),
  getPlaybackRate: (_w, x) => x.getPlaybackRate(), onEnded: (_w, x) => x.onEnded(), getLoop: (_w, x) => x.getLoop(), setLoop: (_w, x, a) => x.setLoop(a[0]! % 2 === 0),
  setLoopStart: (_w, x, a) => x.setLoopStart(pickOf(DT, a[0]!)), setLoopEnd: (_w, x, a) => x.setLoopEnd(pickOf(DT, a[0]!)), getVolume: (_w, x) => x.getVolume(), setVolume: (_w, x, a) => x.setVolume(pickOf([0, 0.5, 1, 3], a[0]!)),
  copy: (w, x, a) => x.copy(audioAt(w, a[0]!), a[1]! % 2 === 0), clone: (w, x, a) => { const c = x.clone(a[0]! % 2 === 0); w.audios.push(c); return c; },
  '=autoplay': (_w, x, a) => { x.autoplay = a[0]! % 2 === 0; }, '=offset': (_w, x, a) => { x.offset = pickOf(DT, a[0]!); }, '=duration': (_w, x, a) => { x.duration = a[0]! % 3 === 0 ? undefined : pickOf([0.5, 1, 4], a[0]!); },
};
const P: Record<string, (w: World, x: Any, a: number[]) => Any> = {
  getRefDistance: (_w, x) => x.getRefDistance(), setRefDistance: (_w, x, a) => x.setRefDistance(pickOf([1, 5, 0, -1], a[0]!)), getRolloffFactor: (_w, x) => x.getRolloffFactor(), setRolloffFactor: (_w, x, a) => x.setRolloffFactor(pickOf([1, 2, 0], a[0]!)),
  getDistanceModel: (_w, x) => x.getDistanceModel(), setDistanceModel: (_w, x, a) => x.setDistanceModel(pickOf(['linear', 'inverse', 'exponential'], a[0]!)), getMaxDistance: (_w, x) => x.getMaxDistance(), setMaxDistance: (_w, x, a) => x.setMaxDistance(pickOf([100, 10, 1e4], a[0]!)),
  setDirectionalCone: (_w, x, a) => x.setDirectionalCone(pickOf([360, 90, 0], a[0]!), pickOf([360, 180], a[1]!), pickOf([0, 0.5, 1], a[2]!)),
};
const N: Record<string, (w: World, a: number[]) => Any> = {
  create: (w, a) => { const x = new w.lib.AudioAnalyser(audioAt(w, a[0]!), a[1]! % 3 === 0 ? undefined : pickOf([32, 64, 2048], a[1]!)); w.analysers.push(x); return x; },
  getFrequencyData: (w, a) => w.analysers[a[0]! % w.analysers.length].getFrequencyData(),
  getAverageFrequency: (w, a) => w.analysers[a[0]! % w.analysers.length].getAverageFrequency(),
};
const W: Record<string, (w: World, a: number[]) => Any> = {
  advance: (w, a) => w.ctx.advance(pickOf(DT, a[0]!)),
  endSource: (w, a) => { const x = audioAt(w, a[0]!); return x.source?.onended?.(); },
  poke: (w, a) => {
    const o = a[0]! % 3 === 0 ? w.listener : a[0]! % 3 === 1 ? audioAt(w, a[1]!) : w.nodes[1 + a[1]! % 3];
    o.position.set(pickOf(DT, a[2]!) * 3, pickOf(DT, a[3]!), a[4]! % 5);
    o.quaternion.set(0, Math.sin(a[5]! / 100), 0, Math.cos(a[5]! / 100));
  },
  update: (w) => w.render(), updateListener: (w, a) => w.listener.updateMatrixWorld(a[0]! % 2 === 0), updateAudio: (w, a) => audioAt(w, a[0]!).updateMatrixWorld(a[1]! % 2 === 0),
};

const apply = (w: World, op: Op, seed: number): unknown => {
  const warns: string[] = [];
  const { warn, error } = console;
  console.warn = (...x: unknown[]) => { warns.push(`warn ${String(x[0])}`); };
  console.error = (...x: unknown[]) => { warns.push(`error ${String(x[0])}`); };
  let result: unknown;
  try {
    result = withSeededRandom(seed, () => {
      if (op.t === 'a') return norm(w, A[op.m]!(w, audioAt(w, op.a[5]!), op.a));
      if (op.t === 'l') return norm(w, L[op.m]!(w, op.a));
      if (op.t === 'p') { const x = positional(w, op.a[5]!); return x === undefined ? 'not-positional' : norm(w, P[op.m]!(w, x, op.a)); }
      if (op.t === 'n') return op.m !== 'create' && w.analysers.length === 0 ? 'no-analyser' : norm(w, N[op.m]!(w, op.a));
      return norm(w, W[op.m]!(w, op.a));
    });
  } catch (e) { result = `throws: ${e instanceof Error ? `${e.name}: ${e.message}` : String(e)}`; } finally { console.warn = warn; console.error = error; }
  return [result, warns];
};

const view = (w: World): unknown => [
  w.ctx.log, w.ctx.currentTime, w.listener.timeDelta, w.listener.filter?.id ?? null, Object.keys(w.listener).join(),
  w.audios.map((a) => [a.isPlaying, a._progress, a._startedAt, a.offset, a.loop, a.detune, a.playbackRate, a.hasPlaybackControl, a.sourceType, a.source?.id ?? null, a.filters.map((f: Any) => f.id), a._connected, a.buffer?.id ?? null, a.autoplay,
    a.loopStart, a.loopEnd, a.duration, Object.keys(a).join(), Array.from(a.position.toArray()), Array.from(a.matrixWorld.elements)]),
  w.analysers.map((x) => [Array.from(x.data as Uint8Array), x.analyser.id, Object.keys(x).join()]),
  Array.from(w.listener.matrixWorld.elements),
];

const play = (recipe: Recipe, seed: number): string | undefined => {
  const real = buildWorld(REAL, recipe, seed);
  const mine = buildWorld(LOCUS, recipe, seed);
  if (recipe.bound) bindWorld(mine);
  for (let i = 0; i < recipe.ops.length; i++) {
    const op = recipe.ops[i]!;
    const a = apply(real, op, seed * 131 + i);
    const b = apply(mine, op, seed * 131 + i);
    const d = firstDiff([a, view(real)], [b, view(mine)]);
    if (d) return `op ${i} ${op.t}.${op.m}(${op.a.join(',')}): ${d} (results ${JSON.stringify(a)} vs ${JSON.stringify(b)})`;
  }
  return undefined;
};

describe('audio surfaces and coverage', () => {
  for (const name of ['AudioListener', 'Audio', 'PositionalAudio', 'AudioAnalyser']) surface(name, false);
  it('every public prototype member of three\'s audio classes has an operation', () => {
    coverage('AudioListener', [...names('l'), 'updateMatrixWorld']);
    coverage('Audio', [...names('a'), 'getOutput']);
    coverage('PositionalAudio', [...names('p'), 'connect', 'disconnect', 'getOutput', 'updateMatrixWorld']);
    coverage('AudioAnalyser', names('n'));
  });
});

describe('audio differential', () => {
  const run = (label: string, seeds: number, bound: boolean) => it(label, () => {
    for (let seed = 1; seed <= seeds; seed++) {
      const recipe = genRecipe(new Rng(seed * 104729), bound);
      expect(play(recipe, seed), `seed ${seed}`).toBeUndefined();
    }
  });
  run('call logs of 150 random operation sequences match three (modern and legacy listener/panner)', 150, false);
  run('with objects bound to engine memory and the deferred render hook: 40 sequences match', 40, true);
});
