#version 300 es
precision highp float;
layout(std140) uniform Globals {
  mat4 uViewProj;
  vec4 uTimeParams;
  vec3 uTint;
  float uExposure;
};
in vec2 vUv;
out vec4 outColor;
void main() {
  outColor = vec4(uTint * uExposure * uTimeParams.x, 1.0) * (uViewProj * vec4(vUv, 0.0, 1.0));
}
