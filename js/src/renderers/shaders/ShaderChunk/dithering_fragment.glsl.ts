// GLSL shader chunk dithering_fragment: three.js GLSL as shipped in the npm build (comments and blank lines stripped by three's build transform).
// Translated from three.js r187 src/renderers/shaders/ShaderChunk/dithering_fragment.glsl.js
export default /* glsl */ "#ifdef DITHERING\n\tgl_FragColor.rgb = dithering( gl_FragColor.rgb );\n#endif";
