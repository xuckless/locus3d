#version 300 es
precision highp float;
precision highp sampler2DShadow;
precision highp sampler2DArray;
precision highp sampler3D;
uniform sampler2D uMap;
uniform sampler2DShadow uShadow;
uniform samplerCube uEnv;
uniform sampler2DArray uLayers;
uniform sampler3D uVolume;
in vec2 vUv;
in vec3 vDir;
out vec4 outColor;
void main() {
  vec4 c = texture(uMap, vUv);
  float s = texture(uShadow, vec3(vUv, 0.5));
  vec4 e = texture(uEnv, vDir);
  vec4 l = texture(uLayers, vec3(vUv, 1.0));
  vec4 v = texture(uVolume, vec3(vUv, 0.25));
  outColor = c * s + e + l + v;
}
