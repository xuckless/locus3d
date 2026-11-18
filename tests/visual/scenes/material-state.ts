// Remaining pipeline state: depthFunc (Greater shows only what is behind), colorWrite false (writes depth only, hiding
// what is drawn later behind it), polygonOffset on coplanar planes, and a stencil mask (stencil: true renderer).
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas, { stencil: true });
  renderer.setClearColor(0x303030, 1);
  const s = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-4, 4, 3, -3, 0.1, 10);
  camera.position.z = 5;
  const plane = (x: number, y: number, z: number, w: number, color: number, extra: object = {}, order = 0) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(w, w), new THREE.MeshBasicMaterial({ color, ...extra }));
    m.position.set(x, y, z);
    m.renderOrder = order;
    s.add(m);
  };
  // depthFunc: the green plane is in front of the red one but draws only where it is behind (none) and beside it.
  plane(-2.5, 1.3, 0, 1.4, 0xff0000);
  plane(-2.2, 1.0, 1, 1.4, 0x00ff00, { depthFunc: THREE.GreaterDepth }, 1);
  // colorWrite false: an invisible occluder in front of a blue plane drawn after it.
  plane(0, 1.3, 1, 1.0, 0xffffff, { colorWrite: false }, 0);
  plane(0.2, 1.1, 0, 1.6, 0x0000ff, {}, 1);
  // polygonOffset: the yellow plane is coplanar with the magenta one and pulled in front.
  plane(2.5, 1.2, 0, 1.6, 0xff00ff);
  plane(2.5, 1.2, 0, 1.0, 0xffff00, { polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -4 }, 1);
  // stencil: a mask writes 1 without color, then a big plane draws only where the stencil equals 1.
  plane(0, -1.5, 0, 1.2, 0xffffff, { colorWrite: false, depthWrite: false, stencilWrite: true, stencilRef: 1, stencilZPass: THREE.ReplaceStencilOp }, 0);
  plane(0.5, -1.5, 0.5, 2.6, 0x00ffff, { stencilWrite: true, stencilRef: 1, stencilFunc: THREE.EqualStencilFunc }, 1);
  renderer.render(s, camera);
};

export default scene;
