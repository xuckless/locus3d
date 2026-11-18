// Minimal structural shapes the shader uniform helpers accept (no runtime imports, no cycles).

/** A shader uniform: anything with a `value` (three's `IUniform`; a `Uniform` satisfies it). */
export interface IUniform<TValue = any> {
  value: TValue;
}

/** What `getUnlitUniformColorSpace` reads from the render target currently bound to a renderer. */
export interface UnlitRenderTargetLike {
  isXRRenderTarget?: boolean | undefined;
  texture: { colorSpace: string };
}

/** What `getUnlitUniformColorSpace` reads from a renderer: the bound render target and the output color space. */
export interface UnlitRendererLike {
  getRenderTarget(): UnlitRenderTargetLike | null;
  outputColorSpace: string;
}
