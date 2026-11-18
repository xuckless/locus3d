// Minimal structural shapes of the renderer-side objects the material hooks receive (no runtime imports, no cycles).

/** The renderer passed to `onBeforeRender` / `onBeforeCompile`; the materials never read from it. */
export interface MaterialRendererLike {}

/** The scene passed to `onBeforeRender`. */
export interface MaterialSceneLike {}

/** The camera passed to `onBeforeRender`. */
export interface MaterialCameraLike {}

/** The geometry passed to `onBeforeRender`. */
export interface MaterialGeometryLike {}

/** The object being rendered, passed to `onBeforeRender`. */
export interface MaterialObjectLike {}

/** The geometry group being rendered, passed to `onBeforeRender`. */
export interface MaterialGroupLike {}

/** The shader object passed to `onBeforeCompile` (three's `WebGLProgramParametersWithUniforms`). */
export interface MaterialProgramParametersLike {}
