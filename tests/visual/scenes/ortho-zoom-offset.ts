// Orthographic camera with zoom and a view offset (the projection matrix carries both), looking down at a grid.
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x101820, 1);
  const s = new THREE.Scene();
  const aspect = canvas.width / canvas.height;
  const camera = new THREE.OrthographicCamera(-2 * aspect, 2 * aspect, 2, -2, 0.1, 20);
  camera.position.set(0, 0, 10);
  camera.zoom = 1.6;
  camera.setViewOffset(canvas.width * 2, canvas.height * 2, canvas.width * 0.6, canvas.height * 0.4, canvas.width, canvas.height);
  for (let x = -3; x <= 3; x++) {
    for (let y = -3; y <= 3; y++) {
      const m = new THREE.Mesh(new THREE.PlaneGeometry(0.8, 0.8), new THREE.MeshBasicMaterial({ color: new THREE.Color().setHSL((x + 3) / 7, 0.6, 0.3 + (y + 3) / 14) }));
      m.position.set(x, y, 0);
      s.add(m);
    }
  }
  renderer.render(s, camera);
};

export default scene;
