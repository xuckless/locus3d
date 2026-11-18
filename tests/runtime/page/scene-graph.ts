// Randomized scene-graph test bound to the real engine (tests/runtime/scene-graph-scenario.ts): main-thread values
// match three bit-for-bit at every step, and after every render the engine's world matrices (what it draws with) equal
// three's matrixWorld at that render for every bound object of the scene and the camera.
import * as THREE from 'three';
import { Query_Out } from '../../../js/src/abi/abi.ts';
import { OrthographicCamera } from '../../../js/src/cameras/OrthographicCamera.ts';
import { BufferAttribute } from '../../../js/src/core/BufferAttribute.ts';
import { BufferGeometry } from '../../../js/src/core/BufferGeometry.ts';
import { Object3D } from '../../../js/src/core/Object3D.ts';
import { node } from '../../../js/src/core/object-state.ts';
import { MeshBasicMaterial } from '../../../js/src/materials/MeshBasicMaterial.ts';
import { Euler } from '../../../js/src/math/Euler.ts';
import { Matrix4 } from '../../../js/src/math/Matrix4.ts';
import { Quaternion } from '../../../js/src/math/Quaternion.ts';
import { Vector3 } from '../../../js/src/math/Vector3.ts';
import { Group } from '../../../js/src/objects/Group.ts';
import { Mesh } from '../../../js/src/objects/Mesh.ts';
import { WebGPURenderer } from '../../../js/src/renderers/WebGPURenderer.ts';
import type { RunMode } from '../../../js/src/runtime/modes.ts';
import { RealArray } from '../../../js/src/runtime/real.ts';
import { Scene } from '../../../js/src/scenes/Scene.ts';
import { Scenario, threeRender, type Lib, type Mismatch } from '../scene-graph-scenario.ts';

export interface SceneGraphResult {
  mode: string;
  seeds: number;
  steps: number;
  renders: number;
  /** Engine world matrices compared (bound objects of the rendered scene, and the camera, after each render). */
  engineChecks: number;
  mismatch: Mismatch | null;
  engineMismatch: string | null;
}

const OURS: Lib = { Object3D, Group, Scene, Vector3, Quaternion, Euler, Matrix4 };

export const run = async (params: URLSearchParams): Promise<SceneGraphResult> => {
  const mode = (params.get('mode') ?? 'worker-shared') as RunMode;
  const seeds = Number(params.get('seeds') ?? 8);
  const steps = Number(params.get('steps') ?? 300);
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = 16;
  document.body.append(canvas);
  const renderer = new WebGPURenderer({ canvas, locusMode: mode });
  await renderer.init();
  const rt = renderer._runtime!;
  const out = () => new RealArray(rt.records.u8.buffer, rt.addresses.query_out + Query_Out.fields.values.offset, 16);
  const triangle = new BufferGeometry().setAttribute('position', new BufferAttribute(new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]), 3));
  const material = new MeshBasicMaterial({ color: 0x44aa88 });
  const result: SceneGraphResult = { mode: rt.mode, seeds, steps, renders: 0, engineChecks: 0, mismatch: null, engineMismatch: null };

  for (let seed = 1; seed <= seeds && result.mismatch === null && result.engineMismatch === null; seed++) {
    let pending: { expected: Map<Object3D, number[]> } | null = null;
    const scenario = new Scenario(
      { lib: THREE as unknown as Lib, render: threeRender, makeExtra: () => new THREE.Mesh(), makeCamera: () => new THREE.OrthographicCamera() },
      {
        lib: OURS,
        render: (scene, camera) => {
          renderer.render(scene, camera);
          result.renders++;
        },
        makeExtra: () => new Mesh(triangle, material),
        makeCamera: () => new OrthographicCamera(),
      },
      seed,
    );
    for (let s = 0; s < steps; s++) {
      scenario.step = s;
      const op = scenario.run();
      scenario.log.push(op);
      if (op.startsWith('render')) {
        // three's values right after this render are what the engine must hold for the scene and the camera.
        const scene = scenario.a[Number(op.slice(7))];
        const expected = new Map<Object3D, number[]>();
        const add = (a: THREE.Object3D) => expected.set(scenario.b[scenario.a.indexOf(a)], [...a.matrixWorld.elements]);
        scene.traverse(add);
        add(scenario.a[2]);
        pending = { expected };
        await rt.presented();
        for (const [o, values] of pending.expected) {
          const b = node(o).binding;
          if (b === null) continue;
          if (rt.query.probe_engine_world(b.slot + 1) !== 1) {
            result.engineMismatch = `seed ${seed} step ${s}: object ${scenario.b.indexOf(o)} has no engine slot`;
            break;
          }
          const got = out();
          result.engineChecks++;
          const k = values.findIndex((v, i) => !Object.is(v, got[i]));
          if (k !== -1) {
            const chain: string[] = [];
            for (let x: Object3D | null = o; x !== null; x = x.parent) {
              const xb = node(x).binding;
              const ok = xb !== null && rt.query.probe_engine_world(xb.slot + 1) === 1 && pending.expected.get(x)?.every((v, i) => Object.is(v, out()[i]));
              chain.push(`${scenario.b.indexOf(x)}(auto=${x.matrixAutoUpdate},wau=${x.matrixWorldAutoUpdate},${ok ? 'ok' : 'BAD'})`);
            }
            result.engineMismatch = `seed ${seed} step ${s}: engine world of object ${scenario.b.indexOf(o)} [${k}] = ${got[k]}, three ${values[k]}; chain ${chain.join(' <- ')}; last ops ${scenario.log.slice(-12).join(' | ')}`;
            break;
          }
        }
        if (result.engineMismatch !== null) break;
      }
      const m = scenario.compare(op, s % 16 === 15 || s === steps - 1);
      if (m !== null) {
        result.mismatch = m;
        break;
      }
    }
  }
  renderer.dispose();
  return result;
};
