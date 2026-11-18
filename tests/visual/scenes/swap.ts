// Swaps after the first render: mesh.geometry, mesh.material (single to array and back), material color, side and
// transparent flags, and a needsUpdate-driven program change (vertexColors); only the final frame is compared.
import { makeRenderer, nextFrame, type AnyScene } from '../kit/scene-kit.ts';

type Swappable = import('three').Mesh<import('three').BufferGeometry, import('three').Material | import('three').Material[]>;

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x202020, 1);
  const s = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(50, canvas.width / canvas.height, 0.1, 50);
  camera.position.set(0, 0, 5);
  const a: Swappable = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), new THREE.MeshBasicMaterial({ color: 0xff0000 }));
  a.position.x = -1.6;
  const b: Swappable = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshBasicMaterial({ color: 0x00ff00 }));
  b.rotation.set(0.4, 0.5, 0);
  const colored = new THREE.BoxGeometry(1, 1, 1);
  const colors: number[] = [];
  for (let i = 0; i < colored.attributes.position!.count; i++) colors.push((i % 3) / 2, ((i + 1) % 3) / 2, ((i + 2) % 3) / 2);
  colored.setAttribute('color', new THREE.Float32BufferAttribute(colors, 3));
  const c = new THREE.Mesh(colored, new THREE.MeshBasicMaterial({ color: 0xffffff }));
  c.position.x = 1.6;
  c.rotation.set(0.6, 0.3, 0);
  s.add(a, b, c);
  renderer.render(s, camera);
  await nextFrame();
  a.geometry = new THREE.CircleGeometry(0.6, 20);
  (a.material as import('three').MeshBasicMaterial).color.set(0x0080ff);
  b.material = [0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x00ffff].map((color) => new THREE.MeshBasicMaterial({ color }));
  c.material.vertexColors = true;
  c.material.needsUpdate = true;
  renderer.render(s, camera);
  await nextFrame();
  b.material = new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.4, side: THREE.DoubleSide });
  renderer.render(s, camera);
};

export default scene;
