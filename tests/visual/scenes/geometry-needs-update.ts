// Attribute updates after the first render: positions rewritten every frame with needsUpdate, a partial update through
// addUpdateRange (the rest of the array changes too, but only the range reaches the GPU), a replaced array of the same
// size, and a smaller `count` without an upload. Ordinary three/webgpu code.
import type { SceneFn } from '../scene.ts';

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** Two triangles, the second offset by dx. */
const pair = (x: number, y: number, dx: number): number[] => [x, y, 0, x + 0.3, y, 0, x + 0.15, y + 0.3, 0, x + dx, y, 0, x + dx + 0.3, y, 0, x + dx + 0.15, y + 0.3, 0];

const scene: SceneFn<'webgpu'> = async (THREE, canvas) => {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false });
  await renderer.init();
  renderer.setPixelRatio(1);
  renderer.setSize(canvas.width, canvas.height, false);
  renderer.setClearColor(0x101810, 1);

  const threeScene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.z = 5;

  // Animated: every frame rewrites the whole array and flags it.
  const animated = new THREE.BufferGeometry();
  const moving = new THREE.BufferAttribute(new Float32Array(pair(-0.9, 0.5, 0.4)), 3);
  animated.setAttribute('position', moving);
  threeScene.add(new THREE.Mesh(animated, new THREE.MeshBasicMaterial({ color: 0xff6040 })));

  // Partial: the whole array changes, but only the first triangle's range is uploaded.
  const partialGeometry = new THREE.BufferGeometry();
  const partial = new THREE.BufferAttribute(new Float32Array(pair(-0.9, 0, 0.4)), 3);
  partialGeometry.setAttribute('position', partial);
  threeScene.add(new THREE.Mesh(partialGeometry, new THREE.MeshBasicMaterial({ color: 0x40ff80 })));

  // Replaced: a new array of the same size.
  const replacedGeometry = new THREE.BufferGeometry();
  const replaced = new THREE.BufferAttribute(new Float32Array(pair(-0.9, -0.5, 0.4)), 3);
  replacedGeometry.setAttribute('position', replaced);
  threeScene.add(new THREE.Mesh(replacedGeometry, new THREE.MeshBasicMaterial({ color: 0x4080ff })));

  // Counted: `count` lowered without an upload, so only the first triangle is drawn.
  const countedGeometry = new THREE.BufferGeometry();
  const counted = new THREE.BufferAttribute(new Float32Array(pair(0.2, 0.5, 0.35)), 3);
  countedGeometry.setAttribute('position', counted);
  threeScene.add(new THREE.Mesh(countedGeometry, new THREE.MeshBasicMaterial({ color: 0xffff40 })));

  renderer.render(threeScene, camera);
  await nextFrame();

  for (let frame = 1; frame <= 4; frame++) {
    const values = pair(-0.9 + frame * 0.1, 0.5, 0.4 + frame * 0.05);
    moving.array.set(values);
    moving.needsUpdate = true;
    if (frame === 2) {
      partial.array.set(pair(0.1, -0.05, 0.4));
      partial.addUpdateRange(0, 9);
      partial.needsUpdate = true;
    }
    if (frame === 3) {
      replaced.array = new Float32Array(pair(0.1, -0.55, 0.45));
      replaced.needsUpdate = true;
      (counted as { count: number }).count = 3;
    }
    renderer.render(threeScene, camera);
    await nextFrame();
  }
};

export default scene;
