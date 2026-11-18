#version 300 es
precision highp float;
in vec3 vNormal;
layout(location = 0) out vec4 outColor;
layout(location = 1) out vec4 outNormal;
layout(location = 2) out vec4 outExtra;
void main() {
  outColor = vec4(1.0, 0.5, 0.2, 1.0);
  outNormal = vec4(normalize(vNormal) * 0.5 + 0.5, 1.0);
  outExtra = vec4(0.0);
}
