// Indexed geometry: a Uint16-indexed quad, a Uint32-indexed shape, and a material array whose geometry has two groups
// with only the first group's material present (three draws the first group only). Ordinary three/webgpu code.
import type { SceneFn } from '../scene.ts';

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

const scene: SceneFn<'webgpu'> = async (THREE, canvas) => {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false });
  await renderer.init();
  renderer.setPixelRatio(1);
  renderer.setSize(canvas.width, canvas.height, false);
  renderer.setClearColor(0x102030, 1);

  const threeScene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.z = 5;

  const quad = new THREE.BufferGeometry();
  quad.setAttribute('position', new THREE.BufferAttribute(new Float32Array([-0.3, -0.3, 0, 0.3, -0.3, 0, 0.3, 0.3, 0, -0.3, 0.3, 0]), 3));
  quad.setIndex([0, 1, 2, 0, 2, 3]);
  const a = new THREE.Mesh(quad, new THREE.MeshBasicMaterial({ color: 0xff8000 }));
  a.position.set(-0.55, 0.45, 0);
  threeScene.add(a);

  const fan = new THREE.BufferGeometry();
  fan.setAttribute('position', new THREE.Float32BufferAttribute([0, 0, 0, 0.35, 0, 0, 0.25, 0.25, 0, 0, 0.35, 0, -0.25, 0.25, 0], 3));
  fan.setIndex(new THREE.BufferAttribute(new Uint32Array([0, 1, 2, 0, 2, 3, 0, 3, 4]), 1));
  const b = new THREE.Mesh(fan, new THREE.MeshBasicMaterial({ color: 0x20c060 }));
  b.position.set(0.45, 0.35, 0);
  threeScene.add(b);

  const grouped = new THREE.BufferGeometry();
  grouped.setAttribute('position', new THREE.Float32BufferAttribute([-0.4, -0.2, 0, 0, -0.2, 0, -0.2, 0.2, 0, 0, -0.2, 0, 0.4, -0.2, 0, 0.2, 0.2, 0], 3));
  grouped.addGroup(0, 3, 0);
  grouped.addGroup(3, 3, 5); // no material at index 5: three skips this group
  const c = new THREE.Mesh(grouped, [new THREE.MeshBasicMaterial({ color: 0x3080ff })]);
  c.position.set(0, -0.5, 0);
  threeScene.add(c);

  for (let i = 0; i < 2; i++) {
    renderer.render(threeScene, camera);
    await nextFrame();
  }
};

export default scene;
