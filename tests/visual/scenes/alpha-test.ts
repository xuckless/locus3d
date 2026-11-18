// alphaTest: a quad whose vertex alpha runs 0 -> 1 (vertexColors with RGBA colors) cut at 0.5, next to an opaque
// reference and a fully transparent material with alphaTest (discarded completely).
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const quad = (THREE: typeof import('three')) => {
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute([-1, -1, 0, 1, -1, 0, 1, 1, 0, -1, 1, 0], 3));
  g.setAttribute('color', new THREE.Float32BufferAttribute([1, 0.2, 0.2, 0, 1, 0.2, 0.2, 1, 0.2, 0.2, 1, 1, 1, 1, 0.2, 0.3], 4));
  g.setIndex([0, 1, 2, 0, 2, 3]);
  return g;
};

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x102030, 1);
  const s = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-4, 4, 3, -3, 0.1, 10);
  camera.position.z = 5;
  const cases = [{ alphaTest: 0.5 }, { alphaTest: 0.25, transparent: true }, { alphaTest: 0 }];
  cases.forEach((params, i) => {
    const m = new THREE.Mesh(quad(THREE), new THREE.MeshBasicMaterial({ vertexColors: true, ...params }));
    m.position.set(-2.6 + i * 2.6, 0.9, 0);
    s.add(m);
  });
  const gone = new THREE.Mesh(new THREE.PlaneGeometry(2, 1), new THREE.MeshBasicMaterial({ color: 0xffffff, opacity: 0.3, transparent: true, alphaTest: 0.5 }));
  gone.position.set(0, -1.8, 0);
  s.add(gone);
  renderer.render(s, camera);
};

export default scene;
