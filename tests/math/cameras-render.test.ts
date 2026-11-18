// Cameras inside scenes that a renderer updates with locus3d's deferred world matrices (fake engine memory, as in
// tests/runtime/unit/scene-graph.test.ts): the randomized scene-graph scenario (transforms, re-parenting, flags, update
// calls, renders) runs against real three with cameras as the camera object and as extra objects inside the scenes. After
// every step every camera's matrixWorldInverse, projectionMatrix and projectionMatrixInverse must equal three's bit for bit,
// whether or not the camera's matrixWorld was read since the render.
import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { OrthographicCamera } from '../../js/src/cameras/OrthographicCamera.ts';
import { PerspectiveCamera } from '../../js/src/cameras/PerspectiveCamera.ts';
import { Object3D } from '../../js/src/core/Object3D.ts';
import { Euler } from '../../js/src/math/Euler.ts';
import { Matrix4 } from '../../js/src/math/Matrix4.ts';
import { Quaternion } from '../../js/src/math/Quaternion.ts';
import { Vector3 } from '../../js/src/math/Vector3.ts';
import { Group } from '../../js/src/objects/Group.ts';
import { defaultFrameParams, FrameCommit } from '../../js/src/renderers/frame-commit.ts';
import { Scene } from '../../js/src/scenes/Scene.ts';
import { Scenario, threeRender, type Lib, type Mismatch } from '../runtime/scene-graph-scenario.ts';
import { fakeRuntime } from '../runtime/unit/fake-runtime.ts';

const OURS: Lib = { Object3D, Group, Scene, Vector3, Quaternion, Euler, Matrix4 };

const PARAMS = defaultFrameParams();

/** The scenario with every camera's derived matrices compared as well. */
class CameraScenario extends Scenario {
  override compare(op: string, all: boolean): Mismatch | null {
    const base = super.compare(op, all);
    if (base !== null) return base;
    for (let i = 0; i < this.a.length; i++) {
      const p = this.a[i], q = this.b[i];
      if (!p.isCamera) continue;
      for (const key of ['matrixWorldInverse', 'projectionMatrix', 'projectionMatrixInverse'] as const) {
        const e = p[key].elements, f = q[key].elements;
        for (let k = 0; k < 16; k++) {
          if (!Object.is(e[k], f[k])) return { step: this.step, op, object: i, what: `${key}[${k}]`, expected: e[k], actual: f[k] };
        }
      }
    }
    return null;
  }
}

/** Alternating camera classes for the camera object and the extras, in the same order on both sides. */
const cameraSides = (kind: 'perspective' | 'orthographic') => {
  let a = 0, b = 0;
  const theirs = (n: number) => (n % 2 === 0 ? new THREE.PerspectiveCamera(60, 1.5, 0.1, 50) : new THREE.OrthographicCamera(-2, 2, 1, -1, 0.1, 50));
  const mine = (n: number) => (n % 2 === 0 ? new PerspectiveCamera(60, 1.5, 0.1, 50) : new OrthographicCamera(-2, 2, 1, -1, 0.1, 50));
  return {
    three: { makeCamera: () => (kind === 'perspective' ? new THREE.PerspectiveCamera() : new THREE.OrthographicCamera()), makeExtra: () => theirs(a++) },
    ours: { makeCamera: () => (kind === 'perspective' ? new PerspectiveCamera() : new OrthographicCamera()), makeExtra: () => mine(b++) },
  };
};

const run = (render: 'detached' | 'bound', kind: 'perspective' | 'orthographic', seeds: number, steps: number) => {
  for (let seed = 1; seed <= seeds; seed++) {
    const sides = cameraSides(kind);
    const frames = render === 'bound' ? new FrameCommit(fakeRuntime()) : null;
    const s = new CameraScenario(
      { lib: THREE as unknown as Lib, render: threeRender, ...sides.three },
      { lib: OURS, render: frames === null ? threeRender : (scene, camera) => frames.render(scene, camera, PARAMS), ...sides.ours },
      seed,
    );
    const m = s.play(steps);
    expect(m, `seed ${seed}: ${JSON.stringify(m)} after ${s.log.slice(-6).join(' | ')}`).toBeNull();
  }
};

describe('cameras in scenes vs three (randomized scene graph)', () => {
  for (const kind of ['perspective', 'orthographic'] as const) {
    it(`detached, ${kind} camera object: every step matches three bit-for-bit`, () => run('detached', kind, 40, 400));
    it(`bound with deferred render updates, ${kind} camera object: every step matches three bit-for-bit`, () => run('bound', kind, 60, 400));
  }
});
