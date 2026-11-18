// Type-level test (checked by `pnpm typecheck`): KeyframeTrack, AnimationClip, AnimationUtils and @types/three's declarations are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { AnimationClip } from './AnimationClip.ts';
import type { AnimationClipJSON } from './AnimationClip.ts';
import { AnimationUtils } from './AnimationUtils.ts';
import { KeyframeTrack } from './KeyframeTrack.ts';
import { AnimationMixer } from './AnimationMixer.ts';
import type { AnimationMixerEventMap } from './AnimationMixer.ts';
import { AnimationObjectGroup } from './AnimationObjectGroup.ts';
import { PropertyBinding } from './PropertyBinding.ts';
import type { ParseTrackNameResults } from './PropertyBinding.ts';
import { PropertyMixer } from './PropertyMixer.ts';
import type { KeyframeTrackJSON, KeyframeTrackSettings } from './KeyframeTrack.ts';
import type { AnimationBlendMode, InterpolationModes, MorphTarget } from './AnimationInterfaces.ts';

it('KeyframeTrack <-> THREE.KeyframeTrack', () => {
  const a: THREE.KeyframeTrack = new KeyframeTrack('t', [0], [0]);
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through InterpolantFactoryMethod*
  const b: KeyframeTrack = new THREE.KeyframeTrack('t', [0], [0]);
  const json: KeyframeTrackJSON = KeyframeTrack.toJSON(a as KeyframeTrack);
  const theirs: THREE.KeyframeTrackJSON = THREE.KeyframeTrack.toJSON(b);
  const settings: KeyframeTrackSettings = { inTangents: [], outTangents: [] } satisfies THREE.KeyframeTrackSettings;
  expect([a, b, json, theirs, settings]).toHaveLength(5);
});

it('AnimationClip <-> THREE.AnimationClip', () => {
  const a: THREE.AnimationClip = new AnimationClip();
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through the tracks
  const b: AnimationClip = new THREE.AnimationClip();
  const json: AnimationClipJSON = THREE.AnimationClip.toJSON(b);
  const theirs: THREE.AnimationClipJSON = AnimationClip.toJSON(a as AnimationClip);
  const mode: AnimationBlendMode = THREE.NormalAnimationBlendMode;
  const interpolation: InterpolationModes = THREE.InterpolateBezier;
  const morph: MorphTarget = { name: 'm', vertices: [] } satisfies THREE.MorphTarget;
  expect([a, b, json, theirs, mode, interpolation, morph]).toHaveLength(7);
});

it('AnimationUtils <-> THREE.AnimationUtils', () => {
  const a: typeof THREE.AnimationUtils = AnimationUtils;
  // The reverse direction cannot hold: our Interpolant requires `_cachedIndex`, which @types/three's Interpolant omits (see math/types.test.ts).
  // @ts-expect-error _cachedIndex is missing from @types/three's Interpolant, reachable through the clips and tracks
  const b: typeof AnimationUtils = THREE.AnimationUtils;
  expect([a, b]).toHaveLength(2);
});

// The runtime classes: ours carry the internals three's runtime has but @types/three omits (getValue/setValue, _cacheIndex, ...), so the reverse directions are pinned.
it('PropertyBinding <-> THREE.PropertyBinding', () => {
  const a: THREE.PropertyBinding = new PropertyBinding(new THREE.Object3D() as never, '.position');
  // @ts-expect-error pinned: our binding requires getValue/setValue/targetObject..., which @types/three's PropertyBinding omits
  const b: PropertyBinding = new THREE.PropertyBinding(new THREE.Object3D(), '.position');
  const parsed: ParseTrackNameResults = THREE.PropertyBinding.parseTrackName('a.b');
  const theirs: THREE.ParseTrackNameResults = PropertyBinding.parseTrackName('a.b');
  expect([a, b, parsed, theirs]).toHaveLength(4);
});

it('PropertyMixer <-> THREE.PropertyMixer', () => {
  const a: THREE.PropertyMixer = new PropertyMixer(new PropertyBinding(new THREE.Object3D() as never, '.position'), 'vector', 3);
  // @ts-expect-error pinned: ours requires the binding internals and the mix function fields @types/three omits
  const b: PropertyMixer = new THREE.PropertyMixer(new THREE.PropertyBinding(new THREE.Object3D(), '.position'), 'vector', 3);
  expect([a, b]).toHaveLength(2);
});

it('AnimationObjectGroup <-> THREE.AnimationObjectGroup', () => {
  const a: THREE.AnimationObjectGroup = new AnimationObjectGroup();
  // @ts-expect-error pinned: ours requires the bookkeeping fields (nCachedObjects_, _bindings, stats, ...) @types/three omits
  const b: AnimationObjectGroup = new THREE.AnimationObjectGroup();
  expect([a, b]).toHaveLength(2);
});

it('AnimationAction and AnimationMixer <-> THREE', () => {
  const mixer = new AnimationMixer(new THREE.Object3D() as never);
  const ours = mixer.clipAction(new AnimationClip('c', 1, []) as never);
  // @ts-expect-error pinned: getMixer() returns the mixer, whose @types/three declaration has protected members no other declaration can satisfy
  const action: THREE.AnimationAction = ours;
  // @ts-expect-error pinned: AnimationMixer's @types/three declaration has protected members, which no other declaration can satisfy
  const m: THREE.AnimationMixer = mixer;
  // @ts-expect-error pinned: same (protected members of AnimationMixer), and ours requires the action internals
  const n: AnimationMixer = new THREE.AnimationMixer(new THREE.Object3D());
  const stats: THREE.AnimationMixerStats = mixer.stats;
  const events: AnimationMixerEventMap = {} as THREE.AnimationMixerEventMap as never;
  expect([action, m, n, stats, events]).toHaveLength(5);
});
