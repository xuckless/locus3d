// GLSL shader chunk fog_vertex: three.js GLSL as shipped in the npm build (comments and blank lines stripped by three's build transform).
// Translated from three.js r187 src/renderers/shaders/ShaderChunk/fog_vertex.glsl.js
export default /* glsl */ "#ifdef USE_FOG\n\tvFogDepth = - mvPosition.z;\n#endif";
