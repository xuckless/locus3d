// Randomized scene-graph differential test against real three (tests/runtime/scene-graph-scenario.ts), detached and
// bound to engine-shaped memory with render() deferring world matrices (fake engine: commits are taken, not applied).
// The same scenario runs bound to the real engine in both run modes in `pnpm test:runtime`.
import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { Commit_Buffer } from '../../../js/src/abi/abi.ts';
import { Object3D } from '../../../js/src/core/Object3D.ts';
import { Euler } from '../../../js/src/math/Euler.ts';
import { Matrix4 } from '../../../js/src/math/Matrix4.ts';
import { Quaternion } from '../../../js/src/math/Quaternion.ts';
import { Vector3 } from '../../../js/src/math/Vector3.ts';
import { Group } from '../../../js/src/objects/Group.ts';
import { defaultFrameParams, FrameCommit } from '../../../js/src/renderers/frame-commit.ts';
import { channelWords, consumeCommits, FrameCommitter } from '../../../js/src/runtime/frame-protocol.ts';
import type { Runtime } from '../../../js/src/runtime/runtime.ts';
import { Scene } from '../../../js/src/scenes/Scene.ts';
import { Scenario, threeRender, type Lib, type Side } from '../scene-graph-scenario.ts';
import { FAKE_ADDRESSES, fakeStore } from './fake-memory.ts';

const OURS: Lib = { Object3D, Group, Scene, Vector3, Quaternion, Euler, Matrix4 };
const THREE_SIDE: Side = { lib: THREE as unknown as Lib, render: threeRender };

/** A Runtime stand-in over fake engine memory: publishes commits and lets a fake engine take them at once. */
const fakeRuntime = (options: { sync?: boolean } = {}) => {
  const { store, engine } = fakeStore(options);
  const ch = channelWords(engine.mem.buffer, FAKE_ADDRESSES);
  const committer = new FrameCommitter(ch);
  let commits = 0;
  const rt = {
    records: store,
    mode: 'main-single',
    state: 'ready',
    beginCommit: () => committer.begin(),
    bufferAddress: (i: number) => ch.buffers[i]!,
    publish: (i: number) => {
      const id = committer.publish(i);
      consumeCommits(ch, (b) => {
        for (const f of [Commit_Buffer.fields.matrix_count, Commit_Buffer.fields.update_count]) store.u32[(ch.buffers[b]! + f.offset) / 4] = 0;
        commits++;
        return ch.i32[ch.commits[b]!]!;
      });
      return id;
    },
    poolGrown: async () => {},
  } as unknown as Runtime;
  return { rt, commits: () => commits, engine };
};

const PARAMS = defaultFrameParams();

describe('scene graph vs three (randomized)', () => {
  it('detached: every step matches three bit-for-bit', () => {
    for (let seed = 1; seed <= 60; seed++) {
      const s = new Scenario(THREE_SIDE, { lib: OURS, render: threeRender }, seed);
      const m = s.play(400);
      expect(m, `seed ${seed}: ${JSON.stringify(m)} after ${s.log.slice(-6).join(' | ')}`).toBeNull();
    }
  });

  it('bound with deferred render updates: every step matches three bit-for-bit', () => {
    for (let seed = 1; seed <= 60; seed++) {
      const { rt } = fakeRuntime();
      const frames = new FrameCommit(rt);
      const s = new Scenario(THREE_SIDE, { lib: OURS, render: (scene, camera) => frames.render(scene, camera, PARAMS) }, seed);
      const m = s.play(400);
      expect(m, `seed ${seed}: ${JSON.stringify(m)} after ${s.log.slice(-6).join(' | ')}`).toBeNull();
    }
  });

  it('bound while the pool is full: objects without slots still match three', () => {
    for (let seed = 1; seed <= 10; seed++) {
      const { rt, engine } = fakeRuntime({ sync: false });
      const frames = new FrameCommit(rt);
      for (let k = 0; k < 4096 - 12; k++) rt.records.allocateSlot('object'); // leave fewer slots than objects
      const s = new Scenario(THREE_SIDE, { lib: OURS, render: (scene, camera) => frames.render(scene, camera, PARAMS) }, seed);
      const m = s.play(300, (op) => { if (op.startsWith('render') && s.step === 150) engine.grow(); });
      expect(m, `seed ${seed}: ${JSON.stringify(m)} after ${s.log.slice(-6).join(' | ')}`).toBeNull();
    }
  });
});
