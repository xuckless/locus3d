// Frustum culling uses the geometry's bounding sphere: meshes whose (deliberately wrong) sphere lies outside the view
// are culled although their triangles are visible, unless frustumCulled is false; a mesh truly outside draws nothing.
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x202830, 1);
  const s = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(50, canvas.width / canvas.height, 0.1, 50);
  camera.position.z = 5;
  const add = (x: number, color: number, culled: boolean, sphereAt: number | null) => {
    const g = new THREE.PlaneGeometry(1.2, 1.2);
    if (sphereAt !== null) g.boundingSphere = new THREE.Sphere(new THREE.Vector3(sphereAt, 0, 0), 0.5);
    const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color }));
    m.position.x = x;
    m.frustumCulled = culled;
    s.add(m);
  };
  add(-1.8, 0xff4040, true, null); // drawn
  add(-0.3, 0x40ff40, true, 40); // sphere far right: culled
  add(1.2, 0x4040ff, false, 40); // same sphere, frustumCulled false: drawn
  add(2.7, 0xffff40, true, -0.2); // sphere slightly off but intersecting: drawn
  renderer.render(s, camera);
};

export default scene;
