// What differs between three's WebGLRenderer and WebGPURenderer for the facade on main, as one table (the engine side of
// the same split is core/render/facade.odin). Each renderer class picks a row.
import { Facade } from '../abi/abi.ts';
import { WebGPUCoordinateSystem } from '../constants.ts';

export interface RendererProfile {
  /** Frame_Record.facade. */
  facade: number;
  /** Constructor defaults three uses. */
  defaults: { alpha: boolean; depth: boolean; stencil: boolean; antialias: boolean; premultipliedAlpha: boolean };
  /** Viewport/scissor to device pixels: WebGLRenderer rounds, three/webgpu floors. */
  round: (v: number) => number;
  /** Viewport/scissor y counts from the bottom (GL) or the top (WebGPU). */
  yUp: boolean;
  /** The renderer forces camera.coordinateSystem to this (three/webgpu) or leaves it (null: WebGLRenderer). */
  coordinateSystem: number | null;
  /** Clear and fog colors in the output color space (WebGL: shaders convert before fog and blending) or working space. */
  encodeUniformColors: boolean;
  /** Which constructor flag premultiplies the clear color: WebGL `premultipliedAlpha`, three/webgpu `alpha`. */
  premultiplyClearBy: 'premultipliedAlpha' | 'alpha';
  /** Frustum for render callbacks: WebGLRenderer always builds it in the WebGL convention, three/webgpu in the camera's. */
  frustumFromCamera: boolean;
  /** render() before the backend is ready: three/webgpu warns; WebGLRenderer has no such state. */
  warnEarlyRender: boolean;
}

export const PROFILES = {
  webgl: {
    facade: Facade.WebGL,
    defaults: { alpha: false, depth: true, stencil: false, antialias: false, premultipliedAlpha: true },
    round: Math.round,
    yUp: true,
    coordinateSystem: null,
    encodeUniformColors: true,
    premultiplyClearBy: 'premultipliedAlpha',
    frustumFromCamera: false,
    warnEarlyRender: false,
  },
  webgpu: {
    facade: Facade.WebGPU,
    defaults: { alpha: true, depth: true, stencil: false, antialias: false, premultipliedAlpha: true },
    round: Math.floor,
    yUp: false,
    coordinateSystem: WebGPUCoordinateSystem,
    encodeUniformColors: false,
    premultiplyClearBy: 'alpha',
    frustumFromCamera: true,
    warnEarlyRender: true,
  },
} as const satisfies Record<string, RendererProfile>;
