#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uMap;
out vec4 outColor;
void main() {
  vec4 t = texture(uMap, vUv);
  if (t.a < 0.5) discard;
  vec2 dx = dFdx(vUv);
  vec2 dy = dFdy(vUv);
  float w = fwidth(vUv.x);
  outColor = vec4(t.rgb * (dx.x + dy.y + w), 1.0);
}
