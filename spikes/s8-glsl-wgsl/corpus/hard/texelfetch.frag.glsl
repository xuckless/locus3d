#version 300 es
precision highp float;
precision highp int;
uniform sampler2D uData;
uniform highp isampler2D uIdx;
in vec2 vUv;
out vec4 outColor;
void main() {
  ivec2 sz = textureSize(uData, 0);
  ivec2 p = ivec2(vUv * vec2(sz));
  vec4 a = texelFetch(uData, p, 0);
  ivec4 i = texelFetch(uIdx, p, 0);
  vec4 b = textureLod(uData, vUv, 2.0);
  vec4 c = textureGrad(uData, vUv, vec2(0.01), vec2(0.01));
  vec4 d = textureOffset(uData, vUv, ivec2(1, 0));
  outColor = a + b + c + d + vec4(i);
}
