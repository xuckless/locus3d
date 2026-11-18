// GLSL shader chunk specularmap_fragment: three.js GLSL as shipped in the npm build (comments and blank lines stripped by three's build transform).
// Translated from three.js r187 src/renderers/shaders/ShaderChunk/specularmap_fragment.glsl.js
export default /* glsl */ "float specularStrength;\n#ifdef USE_SPECULARMAP\n\tvec4 texelSpecular = texture2D( specularMap, vSpecularMapUv );\n\tspecularStrength = texelSpecular.r;\n#else\n\tspecularStrength = 1.0;\n#endif";
