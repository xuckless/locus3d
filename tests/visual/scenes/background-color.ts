// scene.background as a Color (cleared opaque, in the output color space) over a renderer whose clear color differs.
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0xff0000, 0.3);
  const s = new THREE.Scene();
  s.background = new THREE.Color(0x3a7a5a);
  const camera = new THREE.OrthographicCamera(-2, 2, 1.5, -1.5, 0.1, 10);
  camera.position.z = 5;
  s.add(new THREE.Mesh(new THREE.PlaneGeometry(1.5, 1.5), new THREE.MeshBasicMaterial({ color: 0x80b0ff })));
  renderer.render(s, camera);
};

export default scene;
