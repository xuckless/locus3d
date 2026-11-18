// Layers: camera.layers selects which meshes draw (object layers, a mesh on several layers, a Group whose layer the
// camera lacks, which still draws its children, as three tests layers per object).
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x202020, 1);
  const s = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-4, 4, 3, -3, 0.1, 10);
  camera.position.z = 5;
  camera.layers.enable(2);
  camera.layers.disable(0);
  camera.layers.enable(3);
  const add = (x: number, y: number, color: number, layers: number[], parent: import('three').Object3D = s) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(1.2, 1.2), new THREE.MeshBasicMaterial({ color }));
    m.position.set(x, y, 0);
    m.layers.disableAll();
    for (const l of layers) m.layers.enable(l);
    parent.add(m);
    return m;
  };
  add(-2.5, 1.2, 0xff0000, [0]); // hidden
  add(-0.8, 1.2, 0x00ff00, [2]);
  add(0.9, 1.2, 0x0000ff, [1, 3]);
  add(2.6, 1.2, 0xffff00, [1]); // hidden
  const group = new THREE.Group();
  group.layers.set(5);
  s.add(group);
  add(-1.5, -1.2, 0xff00ff, [2], group);
  const late = add(1.5, -1.2, 0x00ffff, [0]);
  late.layers.mask = 1 << 3; // direct mask write
  renderer.render(s, camera);
};

export default scene;
