// setViewport and setScissor/setScissorTest in logical pixels (WebGL y from the bottom, three/webgpu from the top), one
// render: the cleared area follows each renderer's clear rule (WebGL clears inside the scissor only).
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x335577, 1);
  const s = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(50, 1, 0.1, 50);
  camera.position.z = 3;
  const m = new THREE.Mesh(new THREE.BoxGeometry(1.2, 1.2, 1.2), new THREE.MeshBasicMaterial({ color: 0xffaa33 }));
  m.rotation.set(0.5, 0.6, 0);
  s.add(m, new THREE.Mesh(new THREE.PlaneGeometry(6, 6), new THREE.MeshBasicMaterial({ color: 0x225522 })).translateZ(-1));
  renderer.setViewport(40, 30, 220, 220);
  renderer.setScissor(70, 50, 260, 150);
  renderer.setScissorTest(true);
  renderer.render(s, camera);
};

export default scene;
