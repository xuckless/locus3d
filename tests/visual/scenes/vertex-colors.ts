// vertexColors: RGB colors interpolated across triangles and multiplied by material.color, an RGBA color attribute
// (USE_COLOR_ALPHA) on a transparent material, and a material with vertexColors on a geometry without colors.
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x404040, 1);
  const s = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-4, 4, 3, -3, 0.1, 10);
  camera.position.z = 5;
  const tri = (colors: number[], size: number) => {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute([0, 1.2, 0, -1.2, -1, 0, 1.2, -1, 0], 3));
    g.setAttribute('color', new THREE.Float32BufferAttribute(colors, size));
    return g;
  };
  const rgb = new THREE.Mesh(tri([1, 0, 0, 0, 1, 0, 0, 0, 1], 3), new THREE.MeshBasicMaterial({ vertexColors: true }));
  rgb.position.x = -2.6;
  const tinted = new THREE.Mesh(tri([1, 0, 0, 0, 1, 0, 0, 0, 1], 3), new THREE.MeshBasicMaterial({ vertexColors: true, color: 0xffcc66 }));
  const rgba = new THREE.Mesh(tri([1, 1, 0, 1, 0, 1, 1, 0.2, 0, 1, 1, 0.6], 4), new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true }));
  rgba.position.x = 2.6;
  const none = new THREE.Mesh(new THREE.PlaneGeometry(1.5, 0.6), new THREE.MeshBasicMaterial({ vertexColors: true, color: 0xffffff }));
  none.position.y = -2.2;
  s.add(rgb, tinted, rgba, none);
  renderer.render(s, camera);
};

export default scene;
