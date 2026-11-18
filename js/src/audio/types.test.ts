// Type-level test (checked by `pnpm typecheck`): AudioContext and @types/three's declaration are mutually assignable.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import { AudioContext } from './AudioContext.ts';
import { Audio } from './Audio.ts';
import { AudioAnalyser } from './AudioAnalyser.ts';
import { AudioListener } from './AudioListener.ts';
import { PositionalAudio } from './PositionalAudio.ts';
import { FakeAudioContext } from '../../../tests/math/fake-dom.ts';

// The type tests construct objects, so both libraries get the same recording fake context.
const fake = new FakeAudioContext();
AudioContext.setContext(fake as never);
THREE.AudioContext.setContext(fake as never);

it('AudioContext <-> THREE.AudioContext', () => {
  const a: typeof THREE.AudioContext = AudioContext;
  // @ts-expect-error pinned: @types/three's getContext() returns an empty class instance, ours the structural context (decodeAudioData) AudioLoader needs
  const b: typeof AudioContext = THREE.AudioContext;
  expect([a, b]).toHaveLength(2);
});

// The reverse directions are pinned: ours declare the runtime's private state (_timer, _startedAt, _progress, _connected) as required members, which @types/three omits.
it('AudioListener <-> THREE.AudioListener', () => {
  const a: THREE.AudioListener = new AudioListener();
  // @ts-expect-error pinned: _timer is missing from @types/three's AudioListener
  const b: AudioListener = new THREE.AudioListener();
  expect([a, b]).toHaveLength(2);
});

it('Audio, PositionalAudio and AudioAnalyser <-> THREE', () => {
  const listener = new AudioListener();
  const theirListener = new THREE.AudioListener();
  const a: THREE.Audio = new Audio(listener);
  // @ts-expect-error pinned: the listener and the private state are missing from @types/three
  const b: Audio = new THREE.Audio(theirListener);
  const c: THREE.PositionalAudio = new PositionalAudio(listener);
  // @ts-expect-error pinned: as above
  const d: PositionalAudio = new THREE.PositionalAudio(theirListener);
  const e: THREE.AudioAnalyser = new AudioAnalyser(a as Audio);
  const f: AudioAnalyser = new THREE.AudioAnalyser(a);
  expect([a, b, c, d, e, f]).toHaveLength(6);
});
