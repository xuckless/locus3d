// Transparent sorting: overlapping transparent planes added in shuffled depth order over an opaque box; three sorts
// transparent items back to front and opaque ones front to back (by material id first on WebGL).
import { lookingCamera, makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x303030, 1);
  const s = new THREE.Scene();
  const camera = lookingCamera(THREE, canvas, [1.2, 0.8, 4]);
  s.add(new THREE.Mesh(new THREE.BoxGeometry(0.8, 0.8, 0.8), new THREE.MeshBasicMaterial({ color: 0xeeeeee })));
  const planes: [number, number, number][] = [[0.6, 0xff3030, 0.5], [-0.6, 0x30ff30, 0.6], [0, 0x3030ff, 0.4], [1.2, 0xffff30, 0.5], [-1.2, 0x30ffff, 0.7]];
  for (const [z, color, opacity] of planes) {
    const p = new THREE.Mesh(new THREE.PlaneGeometry(1.4, 1.4), new THREE.MeshBasicMaterial({ color, transparent: true, opacity, depthWrite: false }));
    p.position.set(z * 0.4, z * 0.2, z);
    s.add(p);
  }
  // Same depth, written depth: draw order decides.
  const a = new THREE.Mesh(new THREE.PlaneGeometry(0.8, 0.8), new THREE.MeshBasicMaterial({ color: 0xff00ff, transparent: true, opacity: 0.8 }));
  a.position.set(-1.1, -0.6, 0.9);
  s.add(a);
  renderer.render(s, camera);
};

export default scene;
