// GLSL shader chunk batching_vertex: three.js GLSL as shipped in the npm build (comments and blank lines stripped by three's build transform).
// Translated from three.js r187 src/renderers/shaders/ShaderChunk/batching_vertex.glsl.js
export default /* glsl */ "#ifdef USE_BATCHING\n\tmat4 batchingMatrix = getBatchingMatrix( getIndirectIndex( gl_DrawID ) );\n#endif";
