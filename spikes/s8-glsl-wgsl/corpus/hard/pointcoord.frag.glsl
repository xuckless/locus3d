#version 300 es
precision highp float;
out vec4 outColor;
void main() {
  outColor = vec4(gl_PointCoord, 0.0, 1.0);
}
