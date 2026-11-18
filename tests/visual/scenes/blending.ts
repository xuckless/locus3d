// Every blending mode (No, Normal, Additive, Subtractive, Multiply, Custom) with premultipliedAlpha on (bottom row) and
// off (top row), over a two-tone background so both source and destination terms show. Subtractive and Multiply
// require premultipliedAlpha (three logs an error and WebGLRenderer keeps the previous draw's blend state), so the
// top row has two more Custom modes in their place (constant color factors and min/max equations).
import { makeRenderer, type AnyScene } from '../kit/scene-kit.ts';

const scene: AnyScene = async (THREE, canvas) => {
  const renderer = await makeRenderer(THREE, canvas);
  renderer.setClearColor(0x000000, 1);
  const s = new THREE.Scene();
  const aspect = canvas.width / canvas.height;
  const camera = new THREE.OrthographicCamera(-3.2 * aspect / 1.333, 3.2 * aspect / 1.333, 2.4, -2.4, 0.1, 10);
  camera.position.z = 5;
  const back = (color: number, y: number) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(6.4, 2.4), new THREE.MeshBasicMaterial({ color }));
    m.position.set(0, y, -1);
    s.add(m);
  };
  back(0x6080a0, 1.2);
  back(0xa06040, -1.2);
  const modes = [THREE.NoBlending, THREE.NormalBlending, THREE.AdditiveBlending, THREE.SubtractiveBlending, THREE.MultiplyBlending, THREE.CustomBlending];
  for (const [row, premultipliedAlpha] of [false, true].entries()) {
    modes.forEach((blending, i) => {
      const material = new THREE.MeshBasicMaterial({ color: 0xffa040, transparent: true, opacity: 0.6, blending, premultipliedAlpha });
      if (!premultipliedAlpha && (blending === THREE.SubtractiveBlending || blending === THREE.MultiplyBlending)) {
        material.blending = THREE.CustomBlending;
        material.blendColor.set(0x3366cc);
        material.blendAlpha = 0.5;
        material.blendSrc = blending === THREE.SubtractiveBlending ? THREE.ConstantColorFactor : THREE.OneFactor; // WebGL forbids mixing constant color and constant alpha factors
        material.blendDst = blending === THREE.SubtractiveBlending ? THREE.OneMinusConstantColorFactor : THREE.OneFactor;
        material.blendEquation = blending === THREE.SubtractiveBlending ? THREE.AddEquation : THREE.MaxEquation;
      } else if (blending === THREE.CustomBlending) {
        material.blendSrc = THREE.SrcAlphaFactor;
        material.blendDst = THREE.OneMinusSrcColorFactor;
        material.blendEquation = THREE.ReverseSubtractEquation;
        material.blendSrcAlpha = THREE.OneFactor;
        material.blendDstAlpha = THREE.ZeroFactor;
        material.blendEquationAlpha = THREE.AddEquation;
      }
      const m = new THREE.Mesh(new THREE.PlaneGeometry(0.9, 1.6), material);
      m.position.set(-2.6 + i * 1.04, row === 0 ? 1.2 : -1.2, 0);
      s.add(m);
    });
  }
  renderer.render(s, camera);
};

export default scene;
