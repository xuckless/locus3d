// WebGLRenderer: the same renderer facade with WebGLRenderer's rules (renderer-profiles.ts); the engine draws with
// WebGPU behind it. Usable without `init()`: the first render starts the engine (see Renderer.ts). Shape follows
// three.js r187 src/renderers/WebGLRenderer.js.
import { Renderer, type RendererParameters } from './Renderer.ts';
import { PROFILES } from './renderer-profiles.ts';

export type WebGLRendererParameters = RendererParameters;

export class WebGLRenderer extends Renderer {
  readonly isWebGLRenderer = true;

  constructor(parameters: WebGLRendererParameters = {}) {
    super(PROFILES.webgl, parameters);
  }
}
