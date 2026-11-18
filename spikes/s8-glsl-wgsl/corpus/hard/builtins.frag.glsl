#version 300 es
precision highp float;
in vec3 vColor;
out vec4 outColor;
void main() {
  vec3 c = vColor;
  if (!gl_FrontFacing) c = c.bgr;
  c *= gl_FragCoord.x / 512.0;
  outColor = vec4(c, gl_FragCoord.w);
  gl_FragDepth = gl_FragCoord.z * 0.5;
}
