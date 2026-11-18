// One unlit triangle through an orthographic camera, moved between animation frames: ordinary three/webgpu code.
// Only the last position may be visible. Phase 0 exit scene (facade -> shared memory -> commit -> engine -> WebGPU).
import type { SceneFn } from '../scene.ts';

/** Positions per frame; the final one is what the screenshot must show. */
const FRAMES: readonly (readonly [number, number])[] = [[-0.5, 0.3], [0.4, -0.2], [0.15, -0.1]];

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

const scene: SceneFn<'webgpu'> = async (THREE, canvas) => {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false });
  await renderer.init();
  renderer.setPixelRatio(1);
  renderer.setSize(canvas.width, canvas.height, false);
  renderer.setClearColor(0x1a3366, 1);

  const threeScene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.z = 5;

  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.BufferAttribute(new Float32Array([0, 0.8, 0, -0.8, -0.8, 0, 0.8, -0.8, 0]), 3));
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicMaterial({ color: 0xff8000 }));
  threeScene.add(mesh);

  for (const [x, y] of FRAMES) {
    mesh.position.set(x, y, 0);
    renderer.render(threeScene, camera);
    await nextFrame();
  }
};

export default scene;
