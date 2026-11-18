// The renderer facade both WebGLRenderer and WebGPURenderer are (renderer-profiles.ts holds where they differ): three's
// state API on main (size, pixel ratio, viewport, scissor, clear state, sorting, output color space, info, animation
// loop) and render(), which fills the frame record and commits (frame-commit.ts). Shape follows three.js r187
// src/renderers/WebGLRenderer.js and src/renderers/common/Renderer.js.
//
// Start-up (accepted deviation): the engine starts asynchronously. `init()` starts it and resolves when it is ready;
// render() before that starts it too and holds the newest (scene, camera): once ready, that pair is rendered with the
// facade state of that moment. Rendering then never blocks (worker mode draws asynchronously).
import { Alpha_Mode, Fog_Kind, Frame_Flag, Output_Transfer } from '../abi/abi.ts';
import type { Camera } from '../cameras/Camera.ts';
import { LinearSRGBColorSpace, NoToneMapping, SRGBColorSpace, WebGLCoordinateSystem } from '../constants.ts';
import { boundGeometryCount } from '../core/geometry-binding.ts';
import type { Object3D } from '../core/Object3D.ts';
import { Color, type ColorRepresentation } from '../math/Color.ts';
import { ColorManagement } from '../math/ColorManagement.ts';
import { Frustum } from '../math/Frustum.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import type { Vector2 } from '../math/Vector2.ts';
import { Vector4 } from '../math/Vector4.ts';
import { detectCapabilities, selectMode, type RunMode } from '../runtime/modes.ts';
import { startRuntime, type Runtime } from '../runtime/runtime.ts';
import type { Scene } from '../scenes/Scene.ts';
import { error, warn, warnOnce } from '../utils.ts';
import { defaultFrameParams, FrameCommit, type FrameParams } from './frame-commit.ts';
import { collectInvocations, runAfterRender, runBeforeRender } from './render-callbacks.ts';
import type { RendererProfile } from './renderer-profiles.ts';
import { createCapabilities, createExtensions } from './renderer-shims.ts';

export interface RendererParameters {
  canvas?: HTMLCanvasElement;
  context?: unknown;
  alpha?: boolean;
  depth?: boolean;
  stencil?: boolean;
  antialias?: boolean;
  premultipliedAlpha?: boolean;
  preserveDrawingBuffer?: boolean;
  powerPreference?: string;
  failIfMajorPerformanceCaveat?: boolean;
  reversedDepthBuffer?: boolean;
  logarithmicDepthBuffer?: boolean;
  /** three/webgpu: MSAA sample count (overrides `antialias`). */
  samples?: number;
  /** locus3d only: force a run mode instead of picking it from the page's capabilities. */
  locusMode?: RunMode;
}

/** Throws the error every not-yet-supported member raises (never a silent no-op). */
export const notSupported = (member: string, phase: string): never => {
  throw new Error(`locus3d: ${member} is not supported yet (TODO ${phase})`);
};

/** Output color spaces the engine encodes (others: pending, encoded as sRGB). */
const OUTPUT_TRANSFER: Readonly<Record<string, number>> = {
  [SRGBColorSpace]: Output_Transfer.SRGB,
  [LinearSRGBColorSpace]: Output_Transfer.Linear,
};

const _projScreen = /*@__PURE__*/ new Matrix4();
const _frustum = /*@__PURE__*/ new Frustum();
const _rgb = { r: 0, g: 0, b: 0 };

/**
 * Mirrors canvas.width/height as own accessors: after the canvas is transferred to the engine worker its element can
 * no longer be resized, so reads return what setSize asked for (the worker resizes the OffscreenCanvas).
 */
const mirrorCanvasSize = (canvas: HTMLCanvasElement): void => {
  if (Object.prototype.hasOwnProperty.call(canvas, 'width')) return;
  const proto = Object.getOwnPropertyDescriptors(HTMLCanvasElement.prototype);
  for (const key of ['width', 'height'] as const) {
    let value = canvas[key];
    Object.defineProperty(canvas, key, {
      get: () => value,
      set: (v: number) => {
        value = v;
        try { proto[key]!.set!.call(canvas, v); } catch { /* transferred to the engine worker */ }
      },
      enumerable: true,
      configurable: true,
    });
  }
};

/** A pending explicit clear (renderer.clear*): applied by the next render. */
interface PendingClear { color: boolean; depth: boolean; stencil: boolean }

export class Renderer {
  readonly domElement: HTMLCanvasElement;
  autoClear = true;
  autoClearColor = true;
  autoClearDepth = true;
  autoClearStencil = true;
  sortObjects = true;
  clippingPlanes: unknown[] = [];
  localClippingEnabled = false;
  toneMapping: number = NoToneMapping;
  toneMappingExposure = 1.0;
  transmissionResolutionScale = 1.0;
  readonly info: {
    memory: { geometries: number; textures: number };
    render: { frame: number; calls: number; triangles: number; points: number; lines: number };
    programs: null;
    autoReset: boolean;
    reset(): void;
  };
  readonly shadowMap = { enabled: false, autoUpdate: true, needsUpdate: false, type: 1 };
  readonly xr = { enabled: false, isPresenting: false };
  readonly debug = { checkShaderErrors: true, onShaderError: null };
  readonly capabilities: ReturnType<typeof createCapabilities>;
  readonly extensions: ReturnType<typeof createExtensions>;
  #outputColorSpace: string = SRGBColorSpace;
  #profile: RendererProfile;
  #parameters: Required<Pick<RendererParameters, 'alpha' | 'depth' | 'stencil' | 'antialias' | 'premultipliedAlpha' | 'reversedDepthBuffer'>> & { samples: number; locusMode?: RunMode };
  #runtime: Runtime | null = null;
  #frames: FrameCommit | null = null;
  #init: Promise<this> | null = null;
  #pending: { scene: Object3D; camera: Camera } | null = null;
  #clear: PendingClear = { color: false, depth: false, stencil: false };
  #pixelRatio = 1;
  #width: number;
  #height: number;
  #viewport: Vector4;
  #scissor: Vector4;
  #scissorTest = false;
  #clearColor = new Color(0x000000);
  #clearAlpha: number;
  #clearDepth = 1;
  #clearStencil = 0;
  #loop: ((time: number, frame?: unknown) => void) | null = null;
  #loopHandle = 0;
  /** Reused frame record values (no allocation per render). */
  #params: FrameParams;

  constructor(profile: RendererProfile, parameters: RendererParameters = {}) {
    this.#profile = profile;
    const d = profile.defaults;
    if (parameters.context !== undefined) notSupported('the `context` constructor parameter', 'Phase 6 (WebGL2 backend)');
    if (parameters.logarithmicDepthBuffer === true) notSupported('logarithmicDepthBuffer', 'Phase 2 (renderer core)');
    if (parameters.preserveDrawingBuffer === true) warnOnce('locus3d: preserveDrawingBuffer is not supported yet (TODO Phase 2); every frame starts cleared');
    this.#parameters = {
      alpha: parameters.alpha ?? d.alpha,
      depth: parameters.depth ?? d.depth,
      stencil: parameters.stencil ?? d.stencil,
      antialias: parameters.antialias ?? d.antialias,
      premultipliedAlpha: parameters.premultipliedAlpha ?? d.premultipliedAlpha,
      reversedDepthBuffer: parameters.reversedDepthBuffer ?? false,
      samples: parameters.samples ?? ((parameters.antialias ?? d.antialias) ? 4 : 0),
      locusMode: parameters.locusMode,
    };
    if (this.#parameters.alpha && !this.#parameters.premultipliedAlpha) warnOnce('locus3d: alpha without premultipliedAlpha is composited as premultiplied (WebGPU canvases have no straight-alpha mode; TODO Phase 6)');
    this.domElement = parameters.canvas ?? document.createElement('canvas');
    mirrorCanvasSize(this.domElement);
    this.#width = this.domElement.width;
    this.#height = this.domElement.height;
    this.#viewport = new Vector4(0, 0, this.#width, this.#height);
    this.#scissor = new Vector4(0, 0, this.#width, this.#height);
    this.#clearAlpha = this.#parameters.alpha ? 0 : 1;
    this.capabilities = createCapabilities(this.#parameters.samples, this.#parameters.reversedDepthBuffer);
    this.extensions = createExtensions();
    const runtime = () => this.#runtime;
    let resetFrame = -1;
    const fromEngine = (key: 'calls' | 'triangles') => {
      const rt = runtime();
      if (rt === null || rt.engineStats().frames === resetFrame) return 0;
      return rt.renderInfo()[key];
    };
    this.info = {
      memory: { geometries: 0, textures: 0 },
      render: { frame: 0, calls: 0, triangles: 0, points: 0, lines: 0 },
      programs: null,
      autoReset: true,
      reset: () => { resetFrame = runtime()?.engineStats().frames ?? -1; },
    };
    // Engine-reported counts of the newest drawn frame (one frame late in worker mode).
    Object.defineProperty(this.info.render, 'calls', { get: () => fromEngine('calls'), set: () => {}, enumerable: true });
    Object.defineProperty(this.info.render, 'triangles', { get: () => fromEngine('triangles'), set: () => {}, enumerable: true });
    Object.defineProperty(this.info.memory, 'geometries', { get: () => (this.#runtime === null ? 0 : boundGeometryCount(this.#runtime.records)), set: () => {}, enumerable: true });
    this.#params = { ...defaultFrameParams(), facade: profile.facade };
  }

  /** Starts the engine (worker or main thread, see runtime/modes.ts). Rejects if the engine or GPU cannot start. */
  init(): Promise<this> {
    this.#init ??= (async () => {
      const mode = this.#parameters.locusMode ?? selectMode(detectCapabilities(globalThis));
      this.#runtime = await startRuntime(this.domElement, mode);
      this.#frames = new FrameCommit(this.#runtime);
      const pending = this.#pending;
      this.#pending = null;
      if (pending !== null) this.render(pending.scene, pending.camera);
      return this;
    })();
    return this.#init;
  }

  get initialized(): boolean {
    return this.#runtime !== null;
  }

  get outputColorSpace(): string {
    return this.#outputColorSpace;
  }

  set outputColorSpace(colorSpace: string) {
    this.#outputColorSpace = colorSpace;
  }

  getContext(): never {
    return notSupported('renderer.getContext()', 'Phase 6 (WebGL2 backend; the engine draws with WebGPU, possibly in a worker)');
  }

  getContextAttributes(): { alpha: boolean; depth: boolean; stencil: boolean; antialias: boolean; premultipliedAlpha: boolean } {
    const p = this.#parameters;
    return { alpha: p.alpha, depth: p.depth, stencil: p.stencil, antialias: p.samples > 1, premultipliedAlpha: p.premultipliedAlpha };
  }

  getPixelRatio(): number {
    return this.#pixelRatio;
  }

  setPixelRatio(value?: number): void {
    if (value === undefined) return;
    this.#pixelRatio = value;
    this.setSize(this.#width, this.#height, false);
  }

  getSize(target: Vector2): Vector2 {
    return target.set(this.#width, this.#height);
  }

  setSize(width: number, height: number, updateStyle = true): void {
    this.#width = width;
    this.#height = height;
    this.domElement.width = Math.floor(width * this.#pixelRatio);
    this.domElement.height = Math.floor(height * this.#pixelRatio);
    if (updateStyle === true) {
      this.domElement.style.width = `${width}px`;
      this.domElement.style.height = `${height}px`;
    }
    this.setViewport(0, 0, width, height);
  }

  getDrawingBufferSize(target: Vector2): Vector2 {
    return target.set(this.#width * this.#pixelRatio, this.#height * this.#pixelRatio).floor();
  }

  setDrawingBufferSize(width: number, height: number, pixelRatio: number): void {
    this.#width = width;
    this.#height = height;
    this.#pixelRatio = pixelRatio;
    this.domElement.width = Math.floor(width * pixelRatio);
    this.domElement.height = Math.floor(height * pixelRatio);
    this.setViewport(0, 0, width, height);
  }

  getCurrentViewport(target: Vector4): Vector4 {
    return target.copy(this.#viewport).multiplyScalar(this.#pixelRatio).round();
  }

  getViewport(target: Vector4): Vector4 {
    return target.copy(this.#viewport);
  }

  setViewport(x: number | Vector4, y = 0, width = 0, height = 0): void {
    if (typeof x !== 'number') this.#viewport.set(x.x, x.y, x.z, x.w);
    else this.#viewport.set(x, y, width, height);
  }

  getScissor(target: Vector4): Vector4 {
    return target.copy(this.#scissor);
  }

  setScissor(x: number | Vector4, y = 0, width = 0, height = 0): void {
    if (typeof x !== 'number') this.#scissor.set(x.x, x.y, x.z, x.w);
    else this.#scissor.set(x, y, width, height);
  }

  getScissorTest(): boolean {
    return this.#scissorTest;
  }

  setScissorTest(boolean: boolean): void {
    this.#scissorTest = boolean;
  }

  setOpaqueSort(_method: unknown): never {
    return notSupported('renderer.setOpaqueSort()', 'Phase 2 (sorting runs in the engine; custom JS comparators need a main-side render list)');
  }

  setTransparentSort(_method: unknown): never {
    return notSupported('renderer.setTransparentSort()', 'Phase 2 (sorting runs in the engine; custom JS comparators need a main-side render list)');
  }

  getClearColor(target: Color): Color {
    return target.copy(this.#clearColor);
  }

  setClearColor(color: ColorRepresentation, alpha = 1): void {
    this.#clearColor.set(color);
    this.#clearAlpha = alpha;
  }

  getClearAlpha(): number {
    return this.#clearAlpha;
  }

  setClearAlpha(alpha: number): void {
    this.#clearAlpha = alpha;
  }

  getClearDepth(): number {
    return this.#parameters.reversedDepthBuffer ? 1 - this.#clearDepth : this.#clearDepth;
  }

  setClearDepth(depth: number): void {
    this.#clearDepth = depth;
  }

  getClearStencil(): number {
    return this.#clearStencil;
  }

  setClearStencil(stencil: number): void {
    this.#clearStencil = stencil;
  }

  /** Clears with the next render (the drawing buffer lives in the engine; see deviations). */
  clear(color = true, depth = true, stencil = true): void {
    this.#clear.color ||= color;
    this.#clear.depth ||= depth;
    this.#clear.stencil ||= stencil;
  }

  clearColor(): void {
    this.clear(true, false, false);
  }

  clearDepth(): void {
    this.clear(false, true, false);
  }

  clearStencil(): void {
    this.clear(false, false, true);
  }

  getRenderTarget(): null {
    return null;
  }

  setRenderTarget(renderTarget: unknown): void {
    if (renderTarget !== null) notSupported('renderer.setRenderTarget() with a render target', 'Phase 5 (render targets)');
  }

  getActiveCubeFace(): number {
    return 0;
  }

  getActiveMipmapLevel(): number {
    return 0;
  }

  /** Nothing to reset: the engine sets all GPU state per draw. */
  resetState(): void {}

  setAnimationLoop(callback: ((time: number, frame?: unknown) => void) | null): void {
    this.#loop = callback;
    cancelAnimationFrame(this.#loopHandle);
    if (callback === null) return;
    const tick = (time: number) => {
      if (this.#loop !== callback) return;
      this.#loopHandle = requestAnimationFrame(tick);
      callback(time);
    };
    this.#loopHandle = requestAnimationFrame(tick);
  }

  /**
   * Runs three's matrix updates for this render (the scene's deferred, see core/world-matrix.ts), the render callbacks,
   * commits what changed and wakes the engine. Before the engine is ready: starts it and holds the newest pair.
   */
  render(scene: Object3D, camera: Camera): void {
    if (camera !== undefined && camera.isCamera !== true) {
      error('Renderer.render: camera is not an instance of THREE.Camera.');
      return;
    }
    const frames = this.#frames;
    if (frames === null) {
      if (this.#profile.warnEarlyRender) warn('Renderer: .render() called before the backend is initialized. Try using .renderAsync() instead.');
      this.#pending = { scene, camera };
      this.init().catch((e: unknown) => error('locus3d: renderer could not start:', e));
      return;
    }
    if ((camera as { isArrayCamera?: boolean }).isArrayCamera === true) notSupported('rendering with an ArrayCamera', 'Phase 2 (multi-viewport cameras)');
    this.#prepareCamera(camera);
    this.#warnPending(scene as Scene);
    const isScene = (scene as Scene).isScene === true;
    if (isScene) (scene.onBeforeRender as (...args: unknown[]) => void)(this, scene, camera, null);
    this.info.render.frame++;
    const params = this.#fillParams(scene as Scene, camera);
    let invocations: ReturnType<typeof collectInvocations> = [];
    frames.render(scene, camera, params, {
      beforeCommit: () => {
        _projScreen.multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse);
        _frustum.setFromProjectionMatrix(_projScreen, this.#profile.frustumFromCamera ? camera.coordinateSystem : WebGLCoordinateSystem, camera.reversedDepth);
        invocations = collectInvocations(scene, camera, _frustum);
        runBeforeRender(invocations, this, scene, camera);
      },
    });
    this.#clear = { color: false, depth: false, stencil: false };
    runAfterRender(invocations, this, scene, camera);
    if (isScene) (scene.onAfterRender as (...args: unknown[]) => void)(this, scene, camera);
  }

  /** three/webgpu: renders once the backend is ready. */
  async renderAsync(scene: Object3D, camera: Camera): Promise<void> {
    await this.init();
    this.render(scene, camera);
  }

  dispose(): void {
    this.setAnimationLoop(null);
    this.#runtime?.dispose();
  }

  compile(): never {
    return notSupported('renderer.compile()', 'Phase 5 (pipelines are created on first draw)');
  }

  compileAsync(): Promise<never> {
    return Promise.reject(new Error('locus3d: renderer.compileAsync() is not supported yet (TODO Phase 5)'));
  }

  renderBufferDirect(): never {
    return notSupported('renderer.renderBufferDirect()', 'Phase 5 (immediate draws need a main-side draw path)');
  }

  readRenderTargetPixels(): never {
    return notSupported('renderer.readRenderTargetPixels()', 'Phase 5 (readbacks)');
  }

  readRenderTargetPixelsAsync(): Promise<never> {
    return Promise.reject(new Error('locus3d: renderer.readRenderTargetPixelsAsync() is not supported yet (TODO Phase 5)'));
  }

  copyFramebufferToTexture(): never {
    return notSupported('renderer.copyFramebufferToTexture()', 'Phase 5 (textures)');
  }

  copyTextureToTexture(): never {
    return notSupported('renderer.copyTextureToTexture()', 'Phase 5 (textures)');
  }

  initTexture(): never {
    return notSupported('renderer.initTexture()', 'Phase 2 (textures)');
  }

  initRenderTarget(): never {
    return notSupported('renderer.initRenderTarget()', 'Phase 5 (render targets)');
  }

  setEffects(): never {
    return notSupported('renderer.setEffects()', 'Phase 5 (post-processing)');
  }

  forceContextLoss(): never {
    return notSupported('renderer.forceContextLoss()', 'Phase 1 (device loss handling)');
  }

  forceContextRestore(): never {
    return notSupported('renderer.forceContextRestore()', 'Phase 1 (device loss handling)');
  }

  /** @internal locus3d: the running engine (mode, presented()), for tests and the visual harness. */
  get _runtime(): Runtime | null {
    return this.#runtime;
  }

  /** What three's renderers do to the camera before drawing: coordinate system (three/webgpu) and reversed depth. */
  #prepareCamera(camera: Camera): void {
    let update = false;
    if (this.#parameters.reversedDepthBuffer && camera.reversedDepth !== true) {
      camera._reversedDepth = true;
      update = true;
    }
    const cs = this.#profile.coordinateSystem;
    if (cs !== null && camera.coordinateSystem !== cs) {
      camera.coordinateSystem = cs as never;
      update = true;
    }
    if (update) (camera as unknown as { updateProjectionMatrix(): void }).updateProjectionMatrix();
  }

  /** Loud reports for state this step does not draw yet (once each). */
  #warnPending(scene: Scene): void {
    if (this.toneMapping !== NoToneMapping) warnOnce('locus3d: toneMapping other than NoToneMapping is not supported yet (TODO Phase 2: color management); rendered without tone mapping');
    if (OUTPUT_TRANSFER[this.#outputColorSpace] === undefined) warnOnce(`locus3d: outputColorSpace "${this.#outputColorSpace}" is not supported yet (TODO Phase 2); encoded as sRGB`);
    if (this.clippingPlanes.length > 0 || this.localClippingEnabled) warnOnce('locus3d: clipping planes are not supported yet (TODO Phase 2)');
    if (this.shadowMap.enabled) warnOnce('locus3d: shadows are not supported yet (TODO Phase 2: shadows)');
    if (this.xr.enabled) warnOnce('locus3d: WebXR is not supported yet (TODO Phase 5)');
    const background = scene.background as { isColor?: boolean } | null | undefined;
    if (background !== null && background !== undefined && background.isColor !== true) warnOnce('locus3d: scene.background textures are not supported yet (TODO Phase 2: textures); cleared with the clear color');
  }

  /** Device-pixel rectangle (origin top-left) of a logical viewport or scissor, rounded as the profile's renderer does. */
  #deviceRect(r: Vector4, out: [number, number, number, number], height: number): void {
    const round = this.#profile.round;
    const x = round(r.x * this.#pixelRatio);
    const y = round(r.y * this.#pixelRatio);
    const w = round(r.z * this.#pixelRatio);
    const h = round(r.w * this.#pixelRatio);
    out[0] = x;
    out[1] = this.#profile.yUp ? height - y - h : y;
    out[2] = w;
    out[3] = h;
  }

  /** Encodes `color` (working space) as three puts it into clear/fog uniforms for this profile. */
  #uniformColor(color: Color, out: number[], offset: number): void {
    color.getRGB(_rgb, this.#profile.encodeUniformColors ? this.#outputColorSpace : ColorManagement.workingColorSpace);
    out[offset] = _rgb.r;
    out[offset + 1] = _rgb.g;
    out[offset + 2] = _rgb.b;
  }

  #fillParams(scene: Scene, camera: Camera): FrameParams {
    const p = this.#params;
    const parameters = this.#parameters;
    const width = Math.floor(this.#width * this.#pixelRatio);
    const height = Math.floor(this.#height * this.#pixelRatio);
    p.width = width;
    p.height = height;
    p.output = OUTPUT_TRANSFER[this.#outputColorSpace] ?? Output_Transfer.SRGB;
    p.alphaMode = parameters.alpha ? Alpha_Mode.Premultiplied : Alpha_Mode.Opaque;
    p.samples = parameters.samples > 1 ? 4 : 1;
    const background = scene.isScene === true ? scene.background as Color | null : null;
    const colorBackground = background !== null && background !== undefined && (background as { isColor?: boolean }).isColor === true;
    const auto = this.autoClear || colorBackground;
    const pending = this.#clear;
    p.flags = (this.sortObjects ? Frame_Flag.Sort_Objects : 0)
      | (this.#scissorTest ? Frame_Flag.Scissor_Test : 0)
      | ((auto && this.autoClearColor) || pending.color ? Frame_Flag.Clear_Color : 0)
      | ((auto && this.autoClearDepth) || pending.depth ? Frame_Flag.Clear_Depth : 0)
      | ((auto && this.autoClearStencil) || pending.stencil ? Frame_Flag.Clear_Stencil : 0)
      | (parameters.depth ? Frame_Flag.Depth_Buffer : 0)
      | (parameters.stencil ? Frame_Flag.Stencil_Buffer : 0);
    // WebGLBackground / Background.update: a Color background clears opaque; else the renderer's clear color.
    this.#uniformColor(colorBackground ? background : this.#clearColor, p.clearColor, 0);
    const alpha = colorBackground ? 1 : this.#clearAlpha;
    const premultiply = this.#profile.premultiplyClearBy === 'alpha' ? parameters.alpha : parameters.premultipliedAlpha;
    for (let i = 0; i < 3; i++) p.clearColor[i] = p.clearColor[i]! * (premultiply ? alpha : 1);
    p.clearColor[3] = alpha;
    p.clearDepth = this.getClearDepth();
    p.clearStencil = this.#clearStencil;
    this.#deviceRect(this.#viewport, p.viewport, height);
    this.#deviceRect(this.#scissor, p.scissor, height);
    const fog = scene.isScene === true ? scene.fog as { isFog?: boolean; isFogExp2?: boolean; color: Color; near?: number; far?: number; density?: number } | null : null;
    p.fog = fog?.isFogExp2 === true ? Fog_Kind.Exp2 : fog?.isFog === true ? Fog_Kind.Linear : Fog_Kind.None;
    if (fog !== null && fog !== undefined) {
      this.#uniformColor(fog.color, p.fogColor, 0);
      p.fogParams[0] = fog.near ?? 0;
      p.fogParams[1] = fog.far ?? 0;
      p.fogParams[2] = fog.density ?? 0;
    }
    p.overrideMaterial = scene.isScene === true ? scene.overrideMaterial : null;
    return p;
  }
}
