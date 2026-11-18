// Interleaved attributes: positions read from InterleavedBuffers shared with per-vertex colors (stride 6), one with
// position first and one with color first (position at offset 3), and an interleaved buffer updated after the first
// render. Vertex colors are not shown (MeshBasicMaterial.vertexColors is false). Ordinary three/webgpu code.
import type { SceneFn } from '../scene.ts';

const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

const scene: SceneFn<'webgpu'> = async (THREE, canvas) => {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false });
  await renderer.init();
  renderer.setPixelRatio(1);
  renderer.setSize(canvas.width, canvas.height, false);
  renderer.setClearColor(0x181018, 1);

  const threeScene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.z = 5;

  // position (xyz) then color (rgb)
  const first = new THREE.InterleavedBuffer(new Float32Array([
    -0.8, 0.1, 0, 1, 0, 0,
    -0.2, 0.1, 0, 0, 1, 0,
    -0.5, 0.7, 0, 0, 0, 1,
  ]), 6);
  const a = new THREE.BufferGeometry();
  a.setAttribute('position', new THREE.InterleavedBufferAttribute(first, 3, 0));
  a.setAttribute('color', new THREE.InterleavedBufferAttribute(first, 3, 3));
  threeScene.add(new THREE.Mesh(a, new THREE.MeshBasicMaterial({ color: 0xffa040 })));

  // color first, then position; indexed quad
  const second = new THREE.InterleavedBuffer(new Float32Array([
    1, 0, 0, 0.1, 0.1, 0,
    0, 1, 0, 0.7, 0.1, 0,
    0, 0, 1, 0.7, 0.6, 0,
    1, 1, 0, 0.1, 0.6, 0,
  ]), 6);
  const b = new THREE.BufferGeometry();
  b.setAttribute('color', new THREE.InterleavedBufferAttribute(second, 3, 0));
  b.setAttribute('position', new THREE.InterleavedBufferAttribute(second, 3, 3));
  b.setIndex([0, 1, 2, 0, 2, 3]);
  threeScene.add(new THREE.Mesh(b, new THREE.MeshBasicMaterial({ color: 0x40c0ff })));

  // updated after the first render through the attribute's needsUpdate (which flags the buffer)
  const third = new THREE.InterleavedBuffer(new Float32Array([
    -0.6, -0.8, 0, 1, 1, 1,
    0.0, -0.8, 0, 1, 1, 1,
    -0.3, -0.3, 0, 1, 1, 1,
  ]), 6);
  const c = new THREE.BufferGeometry();
  const moved = new THREE.InterleavedBufferAttribute(third, 3, 0);
  c.setAttribute('position', moved);
  threeScene.add(new THREE.Mesh(c, new THREE.MeshBasicMaterial({ color: 0xc0ff40 })));

  renderer.render(threeScene, camera);
  await nextFrame();
  for (let i = 0; i < 3; i++) moved.setX(i, moved.getX(i) + 0.6);
  moved.needsUpdate = true;
  for (let i = 0; i < 2; i++) {
    renderer.render(threeScene, camera);
    await nextFrame();
  }
};

export default scene;
