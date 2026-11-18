// material.side: FrontSide, BackSide and DoubleSide boxes cut open by the camera's near plane would be one way; here
// planes turned away from the camera, a mirrored (negative scale) plane, and a transparent DoubleSide box (three draws
// it in two passes, back faces first).
import { lookingCamera, makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x202020, 1);
  const s = new THREE.Scene();
  const camera = lookingCamera(THREE, canvas, [0, 0, 5]);
  const sides = [THREE.FrontSide, THREE.BackSide, THREE.DoubleSide];
  sides.forEach((side, i) => {
    for (const [j, turned] of [false, true].entries()) {
      const m = new THREE.Mesh(new THREE.PlaneGeometry(0.9, 0.9), new THREE.MeshBasicMaterial({ color: [0xff4040, 0x40ff40, 0x4040ff][i], side }));
      m.position.set(-1.6 + i * 1.1, 1.0 - j * 1.0, 0);
      m.rotation.y = turned ? Math.PI * 0.8 : 0.3;
      s.add(m);
    }
  });
  const mirrored = new THREE.Mesh(new THREE.PlaneGeometry(0.9, 0.9), new THREE.MeshBasicMaterial({ color: 0xffff40 }));
  mirrored.position.set(1.7, 1.0, 0);
  mirrored.scale.x = -1; // negative determinant: three flips the front face
  s.add(mirrored);
  const box = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshBasicMaterial({ color: 0x40ffff, transparent: true, opacity: 0.5, side: THREE.DoubleSide }));
  box.position.set(0, -1.1, 0);
  box.rotation.set(0.5, 0.7, 0);
  s.add(box);
  const single = new THREE.Mesh(new THREE.BoxGeometry(0.8, 0.8, 0.8), new THREE.MeshBasicMaterial({ color: 0xff40ff, transparent: true, opacity: 0.5, side: THREE.DoubleSide, forceSinglePass: true }));
  single.position.set(1.6, -1.1, 0);
  single.rotation.set(0.5, 0.7, 0);
  s.add(single);
  renderer.render(s, camera);
};

export default scene;
