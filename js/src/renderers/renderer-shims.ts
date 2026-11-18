// Minimal `capabilities` and `extensions` objects with the members common libraries probe on WebGLRenderer. Values
// describe what the engine offers (WebGPU core limits), not a WebGL context; there is no context to query (Phase 6).

/** WebGLCapabilities-shaped values. */
export const createCapabilities = (samples: number, reversedDepthBuffer: boolean) => ({
  isWebGL2: true,
  precision: 'highp',
  logarithmicDepthBuffer: false,
  reversedDepthBuffer,
  maxTextures: 16,
  maxVertexTextures: 16,
  maxTextureSize: 8192,
  maxCubemapSize: 8192,
  maxAttributes: 16,
  maxVertexUniforms: 4096,
  maxVaryings: 16,
  maxFragmentUniforms: 4096,
  maxSamples: 4,
  samples,
  getMaxAnisotropy: (): number => 16,
  getMaxPrecision: (): string => 'highp',
  textureFormatReadable: (): boolean => false,
  textureTypeReadable: (): boolean => false,
});

/** WebGLExtensions-shaped: no WebGL extension exists, so `has` is false and `get` null for every name. */
export const createExtensions = () => ({
  has: (_name: string): boolean => false,
  get: (_name: string): null => null,
  init: (): void => {},
});
