// Multi-material: a hand-built geometry with three groups (one draw per group, materialIndex out of order, one group
// pointing past the array), and a BoxGeometry with six materials, one of them transparent and one invisible.
import { lookingCamera, makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x181818, 1);
  const s = new THREE.Scene();
  const camera = lookingCamera(THREE, canvas, [0, 1.5, 5]);
  const g = new THREE.BufferGeometry();
  const positions: number[] = [];
  for (let i = 0; i < 4; i++) positions.push(i * 0.6 - 1.2, -0.4, 0, i * 0.6 - 0.7, -0.4, 0, i * 0.6 - 0.95, 0.4, 0);
  g.setAttribute('position', new THREE.Float32BufferAttribute(positions, 3));
  g.addGroup(0, 3, 2);
  g.addGroup(3, 6, 0);
  g.addGroup(9, 3, 7); // no such material: three skips it
  const flat = new THREE.Mesh(g, [0xff6060, 0x60ff60, 0x6060ff].map((color) => new THREE.MeshBasicMaterial({ color, side: THREE.DoubleSide })));
  flat.position.set(-1.2, 0.9, 0);
  const faces = [0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff].map((color, i) => new THREE.MeshBasicMaterial({ color, transparent: i === 2, opacity: i === 2 ? 0.5 : 1, visible: i !== 4 }));
  const box = new THREE.Mesh(new THREE.BoxGeometry(1.2, 1.2, 1.2), faces);
  box.position.set(1.0, -0.2, 0);
  box.rotation.set(0.6, 0.8, 0);
  s.add(flat, box);
  renderer.render(s, camera);
};

export default scene;
