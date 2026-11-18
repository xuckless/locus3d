#version 300 es
precision highp float;
uniform int uCount;
uniform float uData[16];
in vec2 vUv;
out vec4 outColor;
void main() {
  float acc = 0.0;
  for (int i = 0; i < uCount; i++) {
    if (i > 12) break;
    acc += uData[i];
  }
  int n = int(vUv.x * 4.0);
  while (n > 0) { acc += 0.1; n--; }
  for (int i = 0; i < 4; i++) { if (i == 2) continue; acc += float(i); }
  outColor = vec4(acc);
}
