// MSAA: `antialias: true` (4 samples) on thin rotated triangles and a transparent overlap; msaa-off.ts runs the same
// scene without it.
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

export const msaaScene = (antialias: boolean): AnyScene => async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas, { antialias });
  renderer.setClearColor(0x000000, 1);
  const s = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-2, 2, 1.5, -1.5, 0.1, 10);
  camera.position.z = 5;
  for (let i = 0; i < 6; i++) {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(3, 0.08), new THREE.MeshBasicMaterial({ color: 0xffffff }));
    m.rotation.z = 0.15 + i * 0.5;
    s.add(m);
  }
  const t = new THREE.Mesh(new THREE.CircleGeometry(0.8, 24), new THREE.MeshBasicMaterial({ color: 0x40a0ff, transparent: true, opacity: 0.6 }));
  t.position.set(0.6, 0.3, 0.5);
  s.add(t);
  renderer.render(s, camera);
};

export default msaaScene(true);
