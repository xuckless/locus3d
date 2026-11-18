// Fog (linear) and FogExp2 over a row of boxes receding from the camera; `fog: false` on one material opts it out.
// The module default is linear; fog-exp2.ts reuses it.
import { lookingCamera, makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

export const fogScene = (kind: 'linear' | 'exp2'): AnyScene => async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  const s = new THREE.Scene();
  s.background = new THREE.Color(0x8090a0);
  s.fog = kind === 'linear' ? new THREE.Fog(0x8090a0, 3, 14) : new THREE.FogExp2(0x8090a0, 0.15);
  const camera = lookingCamera(THREE, canvas, [0, 1.2, 4]);
  camera.lookAt(0, 0, -4);
  for (let i = 0; i < 8; i++) {
    const m = new THREE.Mesh(new THREE.BoxGeometry(0.8, 0.8, 0.8), new THREE.MeshBasicMaterial({ color: i % 2 ? 0xd04030 : 0x30a050, fog: i !== 5 }));
    m.position.set(i % 2 ? 0.7 : -0.7, 0, -i * 1.6);
    m.rotation.y = 0.4;
    s.add(m);
  }
  renderer.render(s, camera);
};

export default fogScene('linear');
