// WebGPURenderer (three/webgpu): the renderer facade with three/webgpu's rules (renderer-profiles.ts). Shape follows
// three.js r187 src/renderers/webgpu/WebGPURenderer.js and src/renderers/common/Renderer.js.
import { Renderer, type RendererParameters } from './Renderer.ts';
import { PROFILES } from './renderer-profiles.ts';

export type WebGPURendererParameters = RendererParameters;

export class WebGPURenderer extends Renderer {
  readonly isWebGPURenderer = true;

  constructor(parameters: WebGPURendererParameters = {}) {
    super(PROFILES.webgpu, parameters);
  }

  /** three/webgpu starts its loop once the backend is ready. */
  override async setAnimationLoop(callback: ((time: number, frame?: unknown) => void) | null): Promise<void> {
    if (!this.initialized) await this.init();
    super.setAnimationLoop(callback);
  }

  async clearAsync(color = true, depth = true, stencil = true): Promise<void> {
    await this.init();
    this.clear(color, depth, stencil);
  }
}
