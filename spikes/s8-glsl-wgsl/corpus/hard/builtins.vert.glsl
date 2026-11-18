#version 300 es
precision highp float;
in vec3 position;
uniform mat4 uMVP;
out vec3 vColor;
void main() {
  gl_PointSize = 4.0 + float(gl_VertexID % 3);
  vColor = vec3(float(gl_InstanceID) * 0.1, float(gl_VertexID) * 0.01, 1.0);
  gl_Position = uMVP * vec4(position, 1.0);
}
