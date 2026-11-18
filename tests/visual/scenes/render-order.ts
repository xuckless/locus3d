// renderOrder: overlapping opaque planes with depthTest off drawn in renderOrder (lower first), a Group's renderOrder
// handed down to its children (groupOrder sorts before the children's own renderOrder), transparent ones likewise.
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x101010, 1);
  const s = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-4, 4, 3, -3, 0.1, 10);
  camera.position.z = 5;
  const plane = (x: number, y: number, color: number, renderOrder: number, extra: object = {}) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(1.6, 1.6), new THREE.MeshBasicMaterial({ color, depthTest: false, ...extra }));
    m.position.set(x, y, 0);
    m.renderOrder = renderOrder;
    return m;
  };
  s.add(plane(-2.4, 1, 0xff0000, 2), plane(-1.8, 0.6, 0x00ff00, 1), plane(-1.2, 0.2, 0x0000ff, 3));
  const group = new THREE.Group();
  group.renderOrder = -1; // its children sort before everything at groupOrder 0
  group.add(plane(1.2, 1, 0xffff00, 10), plane(1.8, 0.6, 0x00ffff, 5));
  s.add(group, plane(2.4, 0.2, 0xff00ff, -5));
  const t = { transparent: true, opacity: 0.7 };
  s.add(plane(-0.6, -1.4, 0xffffff, 1, t), plane(0, -1.8, 0xff8000, 0, t), plane(0.6, -2.2, 0x8000ff, -1, t));
  renderer.render(s, camera);
};

export default scene;
