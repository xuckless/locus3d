// Perspective camera and depth: interpenetrating BoxGeometry cubes and a ground plane, unlit colors (depth test/write).
import { lookingCamera, makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x202830, 1);
  const s = new THREE.Scene();
  const camera = lookingCamera(THREE, canvas, [2.5, 2, 3.5]);
  const colors = [0xc0504d, 0x4f81bd, 0x9bbb59];
  colors.forEach((color, i) => {
    const cube = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshBasicMaterial({ color }));
    cube.position.set((i - 1) * 0.6, 0, (i - 1) * -0.3);
    cube.rotation.set(0.3 * i, 0.5 + 0.4 * i, 0);
    s.add(cube);
  });
  const ground = new THREE.Mesh(new THREE.PlaneGeometry(4, 4), new THREE.MeshBasicMaterial({ color: 0x555555 }));
  ground.rotation.x = -Math.PI / 2;
  ground.position.y = -0.4;
  s.add(ground);
  renderer.render(s, camera);
};

export default scene;
