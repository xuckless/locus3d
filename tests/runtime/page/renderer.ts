// Renderer facade test against real three's WebGLRenderer in the same page: for a table of scenes (multi-material,
// two-pass transparent DoubleSide, frustum culling, layers, invisible parents, draw ranges, override material, many
// meshes), renderer.info.render.calls/triangles after one render must equal three's; onBeforeRender/onAfterRender
// must run for the same (object, material, group) items with three's arguments; plus the facade's state API
// (canvas size in worker mode, held render before init, not-supported members).
import * as THREE from 'three';
import * as LOCUS from '../../../js/src/index.ts';
import type { RunMode } from '../../../js/src/runtime/modes.ts';

type Lib = typeof THREE;

/** A scene builder for one lib; returns the scene and camera to render. */
type Build = (lib: Lib) => { scene: THREE.Scene; camera: THREE.Camera };

const camera = (lib: Lib) => {
  const c = new lib.PerspectiveCamera(50, 1, 0.1, 100);
  c.position.set(0, 0, 6);
  return c;
};

const box = (lib: Lib, material: THREE.Material | THREE.Material[] = new lib.MeshBasicMaterial()) => new lib.Mesh(new lib.BoxGeometry(1, 1, 1), material);

const CASES: Record<string, Build> = {
  'one box': (lib) => ({ scene: new lib.Scene().add(box(lib)), camera: camera(lib) }),
  'multi-material box, one invisible material': (lib) => {
    const materials = [0, 1, 2, 3, 4, 5].map((i) => new lib.MeshBasicMaterial({ visible: i !== 3 }));
    return { scene: new lib.Scene().add(box(lib, materials)), camera: camera(lib) };
  },
  'transparent DoubleSide (two passes) and forceSinglePass': (lib) => {
    const a = box(lib, new lib.MeshBasicMaterial({ transparent: true, side: lib.DoubleSide }));
    const b = box(lib, new lib.MeshBasicMaterial({ transparent: true, side: lib.DoubleSide, forceSinglePass: true }));
    b.position.x = 1.5;
    return { scene: new lib.Scene().add(a, b), camera: camera(lib) };
  },
  'frustum culling': (lib) => {
    const outside = box(lib);
    outside.position.x = 40;
    const kept = box(lib);
    kept.position.x = 40;
    kept.frustumCulled = false;
    return { scene: new lib.Scene().add(box(lib), outside, kept), camera: camera(lib) };
  },
  'layers and invisible parents': (lib) => {
    const s = new lib.Scene();
    const other = box(lib);
    other.layers.set(3);
    const hidden = new lib.Group();
    hidden.visible = false;
    hidden.add(box(lib));
    const invisible = box(lib);
    invisible.visible = false;
    s.add(box(lib), other, hidden, invisible);
    return { scene: s, camera: camera(lib) };
  },
  'draw ranges and groups without materials': (lib) => {
    const a = box(lib);
    a.geometry.setDrawRange(6, 9);
    const b = box(lib, [new lib.MeshBasicMaterial(), new lib.MeshBasicMaterial()]); // groups 2..5 have no material
    b.geometry.setDrawRange(3, 30);
    return { scene: new lib.Scene().add(a, b), camera: camera(lib) };
  },
  'override material': (lib) => {
    const s = new lib.Scene().add(box(lib, [new lib.MeshBasicMaterial(), new lib.MeshBasicMaterial({ transparent: true, side: lib.DoubleSide })]));
    s.overrideMaterial = new lib.MeshBasicMaterial({ color: 0xff0000 });
    return { scene: s, camera: camera(lib) };
  },
  'many meshes': (lib) => {
    const s = new lib.Scene();
    const geometry = new lib.BoxGeometry(0.1, 0.1, 0.1);
    for (let i = 0; i < 300; i++) {
      const m = new lib.Mesh(geometry, new lib.MeshBasicMaterial({ transparent: i % 3 === 0 }));
      m.position.set((i % 20) * 0.3 - 3, Math.floor(i / 20) * 0.3 - 2, (i % 7) * -0.5);
      s.add(m);
    }
    return { scene: s, camera: camera(lib) };
  },
};

/** One callback invocation, as comparable data. */
type Call = string;

/** Records every onBeforeRender/onAfterRender call of the meshes in `scene` with its arguments. */
const recordCallbacks = (scene: THREE.Scene, renderer: unknown, camera: THREE.Camera, calls: Call[]) => {
  const names = new Map<object, string>();
  let n = 0;
  scene.traverse((o) => {
    names.set(o, `o${n++}`);
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    materials.forEach((m, i) => names.set(m, `m${i}`));
    if (scene.overrideMaterial) names.set(scene.overrideMaterial, 'override');
    for (const hook of ['onBeforeRender', 'onAfterRender'] as const) {
      o[hook] = (r: unknown, s: unknown, c: unknown, geometry: unknown, material: object, group: THREE.Group | { start: number; count: number } | null) => {
        const ok = r === renderer && s === scene && c === camera && geometry === mesh.geometry;
        calls.push(`${hook} ${names.get(o)} ${names.get(material)} ${group === null ? '-' : `${(group as { start: number }).start}+${(group as { count: number }).count}`} ${ok ? '' : 'BAD-ARGS'}`);
      };
    }
  });
};

export interface RendererCase { name: string; three: { calls: number; triangles: number; callbacks: Call[] }; locus: { calls: number; triangles: number; callbacks: Call[] } }

export interface RendererResult {
  mode: string;
  cases: RendererCase[];
  state: { canvasWidth: number; canvasHeight: number; drawingBuffer: number[]; heldRenderDrawn: boolean; heldCalls: number; throws: string[] };
}

const newCanvas = () => {
  const c = document.createElement('canvas');
  c.width = c.height = 64;
  document.body.append(c);
  return c;
};

export const run = async (params: URLSearchParams): Promise<RendererResult> => {
  const mode = (params.get('mode') ?? 'worker-shared') as RunMode;
  const three = new THREE.WebGLRenderer({ canvas: newCanvas() });
  const ours = new LOCUS.WebGLRenderer({ canvas: newCanvas(), locusMode: mode });

  // Held render before init: the frame is drawn once the engine is ready.
  const held = CASES['one box']!(LOCUS as unknown as Lib);
  ours.render(held.scene as never, held.camera as never);
  await ours.init();
  await ours._runtime!.presented();
  const heldCalls = ours.info.render.calls;

  const cases: RendererCase[] = [];
  for (const [name, build] of Object.entries(CASES)) {
    const a = build(THREE);
    const b = build(LOCUS as unknown as Lib);
    const threeCalls: Call[] = [];
    const ourCalls: Call[] = [];
    recordCallbacks(a.scene, three, a.camera, threeCalls);
    recordCallbacks(b.scene, ours, b.camera, ourCalls);
    three.render(a.scene, a.camera);
    ours.render(b.scene as never, b.camera as never);
    await ours._runtime!.presented();
    cases.push({
      name,
      three: { calls: three.info.render.calls, triangles: three.info.render.triangles, callbacks: threeCalls.sort() },
      locus: { calls: ours.info.render.calls, triangles: ours.info.render.triangles, callbacks: ourCalls.sort() },
    });
  }

  ours.setPixelRatio(1.5);
  ours.setSize(100, 40);
  const size = ours.getDrawingBufferSize(new LOCUS.Vector2());
  const throws: string[] = [];
  for (const call of [() => ours.getContext(), () => ours.compile(), () => ours.setRenderTarget({} as never), () => ours.setOpaqueSort(() => 0)]) {
    try { call(); throws.push('did not throw'); } catch (e) { throws.push((e as Error).message); }
  }
  const result = {
    mode: ours._runtime!.mode,
    cases,
    state: { canvasWidth: ours.domElement.width, canvasHeight: ours.domElement.height, drawingBuffer: [size.x, size.y], heldRenderDrawn: heldCalls === 1, heldCalls, throws },
  };
  ours.dispose();
  three.dispose();
  return result;
};
