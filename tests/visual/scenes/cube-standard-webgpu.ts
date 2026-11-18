// The cube-standard scene rendered through WebGPURenderer (three/webgpu), the path locus3d targets.
import type { SceneFn } from '../scene.ts';

const scene: SceneFn<'webgpu'> = async (THREE, canvas) => {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false });
  await renderer.init();
  renderer.setPixelRatio(1);
  renderer.setSize(canvas.width, canvas.height, false);
  renderer.setClearColor(0x202830, 1);

  const threeScene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(50, canvas.width / canvas.height, 0.1, 100);
  camera.position.set(2.2, 1.8, 3);
  camera.lookAt(0, 0, 0);

  const cube = new THREE.Mesh(
    new THREE.BoxGeometry(1, 1, 1),
    new THREE.MeshStandardMaterial({ color: 0xc0504d, roughness: 0.5, metalness: 0.1 }),
  );
  cube.rotation.set(0.4, 0.6, 0);
  threeScene.add(cube);

  threeScene.add(new THREE.AmbientLight(0xffffff, 0.4));
  const key = new THREE.DirectionalLight(0xffffff, 3);
  key.position.set(3, 4, 2);
  threeScene.add(key);

  renderer.render(threeScene, camera);
};

export default scene;
