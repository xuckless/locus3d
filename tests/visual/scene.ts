// Contract for a visual scene module: draw once, deterministically, onto the given canvas.

/** The `three`-shaped namespaces a scene receives, per renderer family (real three or locus3d). */
export interface ThreeNamespaces {
  webgl: typeof import('three');
  webgpu: typeof import('three/webgpu');
}

/** Which renderer family a scene uses; selects the `three` / `three/webgpu` (or `locus3d` / `locus3d/webgpu`) entry. */
export type RendererKind = keyof ThreeNamespaces;

/** Default export of every scene module; resolves when the frame is fully drawn (submitted, not necessarily presented). */
export type SceneFn<K extends RendererKind = 'webgl'> = (THREE: ThreeNamespaces[K], canvas: HTMLCanvasElement) => Promise<void>;
