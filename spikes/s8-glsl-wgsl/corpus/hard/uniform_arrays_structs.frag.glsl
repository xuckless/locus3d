#version 300 es
precision highp float;
struct Light { vec3 position; vec3 color; float intensity; };
uniform Light uLights[4];
uniform vec3 uColors[3];
uniform mat4 uMats[2];
uniform float uWeights[8];
uniform Light uKey;
in vec3 vPos;
out vec4 outColor;
void main() {
  vec3 acc = vec3(0.0);
  for (int i = 0; i < 4; i++) {
    vec3 d = uLights[i].position - vPos;
    acc += uLights[i].color * uLights[i].intensity / (1.0 + dot(d, d));
  }
  acc += uColors[1] * uWeights[3] + (uMats[1] * vec4(vPos, 1.0)).xyz + uKey.color;
  outColor = vec4(acc, 1.0);
}
