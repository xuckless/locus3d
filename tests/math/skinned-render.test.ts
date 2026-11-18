// SkinnedMesh.bindMatrixInverse inside scenes a renderer updates with locus3d's deferred world matrices (fake engine
// memory, see tests/runtime/unit/fake-runtime.ts): after every render it must equal what three's scene.updateMatrixWorld
// leaves, bit for bit, for both bind modes and with the mesh moved, re-parented and rebound between renders.
import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { PerspectiveCamera } from '../../js/src/cameras/PerspectiveCamera.ts';
import { AttachedBindMode, DetachedBindMode } from '../../js/src/constants.ts';
import { BufferGeometry } from '../../js/src/core/BufferGeometry.ts';
import { MeshBasicMaterial } from '../../js/src/materials/MeshBasicMaterial.ts';
import { Matrix4 } from '../../js/src/math/Matrix4.ts';
import { Group } from '../../js/src/objects/Group.ts';
import { SkinnedMesh } from '../../js/src/objects/SkinnedMesh.ts';
import { defaultFrameParams, FrameCommit } from '../../js/src/renderers/frame-commit.ts';
import { Scene } from '../../js/src/scenes/Scene.ts';
import { fakeRuntime } from '../runtime/unit/fake-runtime.ts';

/** One side of the comparison: a scene with a group holding two skinned meshes (attached and detached bind mode). */
const build = (lib: { Scene: any; Group: any; SkinnedMesh: any; BufferGeometry: any; MeshBasicMaterial: any; PerspectiveCamera: any; Matrix4: any }) => {
  const scene = new lib.Scene();
  const group = new lib.Group();
  const meshes = [AttachedBindMode, DetachedBindMode].map((mode) => {
    const m = new lib.SkinnedMesh(new lib.BufferGeometry(), new lib.MeshBasicMaterial());
    m.bindMode = mode;
    m.bindMatrix.copy(new lib.Matrix4().makeTranslation(1, 2, 3));
    group.add(m);
    return m;
  });
  scene.add(group);
  return { scene, group, meshes, camera: new lib.PerspectiveCamera() };
};

describe('SkinnedMesh in rendered scenes vs three', () => {
  it('bindMatrixInverse equals three\'s after every deferred render', () => {
    const theirs = build(THREE as never);
    const ours = build({ Scene, Group, SkinnedMesh, BufferGeometry, MeshBasicMaterial, PerspectiveCamera, Matrix4 });
    const frames = new FrameCommit(fakeRuntime());
    const params = defaultFrameParams();
    const steps: ((s: typeof ours) => void)[] = [
      (s) => s.group.position.set(1, -2, 0.5),
      (s) => s.meshes[0]!.rotation.set(0.3, 0.1, -0.7),
      (s) => s.meshes[1]!.scale.set(2, 0.5, 1),
      (s) => s.scene.add(s.meshes[0]!),
      (s) => s.meshes[1]!.bind(s.meshes[1]!.skeleton, new (s.meshes[1]!.bindMatrix.constructor as typeof Matrix4)().makeRotationZ(0.4)),
      (s) => s.group.quaternion.set(0, 0.6, 0, 0.8),
    ];
    for (const [i, step] of steps.entries()) {
      step(theirs as never);
      step(ours);
      theirs.scene.updateMatrixWorld();
      frames.render(ours.scene, ours.camera, params);
      for (let k = 0; k < 2; k++) {
        expect(Array.from(ours.meshes[k]!.bindMatrixInverse.elements), `step ${i} mesh ${k}`).toEqual(Array.from(theirs.meshes[k]!.bindMatrixInverse.elements));
      }
    }
  });
});
