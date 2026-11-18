// GLSL shader chunk begin_vertex: three.js GLSL as shipped in the npm build (comments and blank lines stripped by three's build transform).
// Translated from three.js r187 src/renderers/shaders/ShaderChunk/begin_vertex.glsl.js
export default /* glsl */ "vec3 transformed = vec3( position );\n#ifdef USE_ALPHAHASH\n\tvPosition = vec3( position );\n#endif";
