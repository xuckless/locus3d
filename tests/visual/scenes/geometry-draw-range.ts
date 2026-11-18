// drawRange: a non-indexed strip and an indexed strip drawn partially, then their ranges changed after the first render
// (setDrawRange and a direct `drawRange.count` write). Ordinary three/webgpu code.
import type { SceneFn } from '../scene.ts';

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** Four triangles side by side, as 12 vertices starting at x0. */
const strip = (x0: number): number[] => {
  const out: number[] = [];
  for (let i = 0; i < 4; i++) {
    const x = x0 + i * 0.4;
    out.push(x, 0, 0, x + 0.35, 0, 0, x + 0.17, 0.3, 0);
  }
  return out;
};

const scene: SceneFn<'webgpu'> = async (THREE, canvas) => {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false });
  await renderer.init();
  renderer.setPixelRatio(1);
  renderer.setSize(canvas.width, canvas.height, false);
  renderer.setClearColor(0x202020, 1);

  const threeScene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.z = 5;

  const plain = new THREE.BufferGeometry();
  plain.setAttribute('position', new THREE.Float32BufferAttribute(strip(-0.8), 3));
  plain.setDrawRange(3, 6); // triangles 1 and 2
  const a = new THREE.Mesh(plain, new THREE.MeshBasicMaterial({ color: 0xffc000 }));
  a.position.y = 0.35;
  threeScene.add(a);

  const indexed = new THREE.BufferGeometry();
  indexed.setAttribute('position', new THREE.Float32BufferAttribute(strip(-0.8), 3));
  indexed.setIndex([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
  indexed.setDrawRange(6, Infinity); // triangles 2 and 3
  const b = new THREE.Mesh(indexed, new THREE.MeshBasicMaterial({ color: 0x40a0ff }));
  b.position.y = -0.1;
  threeScene.add(b);

  const empty = new THREE.BufferGeometry();
  empty.setAttribute('position', new THREE.Float32BufferAttribute(strip(-0.8), 3));
  empty.setDrawRange(0, 0); // nothing
  const c = new THREE.Mesh(empty, new THREE.MeshBasicMaterial({ color: 0xff0000 }));
  c.position.y = -0.6;
  threeScene.add(c);

  renderer.render(threeScene, camera);
  await nextFrame();

  plain.drawRange.count = 3; // only triangle 1 from now on
  indexed.setDrawRange(0, 7.5); // fractional: 7.5 indices, two full triangles drawn
  empty.drawRange.count = Infinity;
  empty.drawRange.start = 9; // triangle 3

  for (let i = 0; i < 2; i++) {
    renderer.render(threeScene, camera);
    await nextFrame();
  }
};

export default scene;
