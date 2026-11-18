// Shared setup for the renderer-core scenes: one module runs on either namespace (three / three/webgpu, or locus3d's),
// creating the renderer that namespace has. Scenes stay ordinary three code; this only removes boilerplate.
type Three = typeof import('three');

/** A scene module usable with both renderer families (the table's `renderer` picks the namespace). */
export type AnyScene = (THREE: Three, canvas: HTMLCanvasElement) => Promise<void>;

/** Renderer of the namespace (WebGPURenderer for three/webgpu, else WebGLRenderer), sized to the canvas at ratio 1. */
export const makeRenderer = async (THREE: Three, canvas: HTMLCanvasElement, params: Record<string, unknown> = {}) => {
  const lib = THREE as unknown as Record<string, new (p: object) => import('three').WebGLRenderer & { init?(): Promise<unknown> }>;
  const Renderer = lib.WebGPURenderer ?? lib.WebGLRenderer!;
  const renderer = new Renderer({ canvas, antialias: false, ...params });
  if ('WebGPURenderer' in lib) await renderer.init!();
  renderer.setPixelRatio(1);
  renderer.setSize(canvas.width, canvas.height, false);
  return renderer;
};

export const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

/** A perspective camera at `position` looking at the origin, with the canvas aspect. */
export const lookingCamera = (THREE: Three, canvas: HTMLCanvasElement, position: [number, number, number], fov = 50) => {
  const camera = new THREE.PerspectiveCamera(fov, canvas.width / canvas.height, 0.1, 100);
  camera.position.set(...position);
  camera.lookAt(0, 0, 0);
  return camera;
};
