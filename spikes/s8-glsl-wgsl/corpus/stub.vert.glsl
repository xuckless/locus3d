#version 300 es
// Companion stage for fragment-only hard cases: declares every varying the hard cases read.
in vec3 position;
uniform mat4 uMVP;
out vec2 vUv;
out vec3 vDir;
out vec3 vNormal;
out vec3 vPos;
out vec3 vColor;
void main() {
  vUv = position.xy; vDir = position; vNormal = position; vPos = position; vColor = position;
  gl_Position = uMVP * vec4(position, 1.0);
}
