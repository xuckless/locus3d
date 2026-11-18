#version 300 es
#define USE_FOO
#define STEPS 3
#define SQR(x) ((x) * (x))
precision mediump float;
precision lowp int;
in highp vec2 vUv;
uniform lowp float uA;
uniform mediump vec3 uB;
out vec4 outColor;
void main() {
  float v = 0.0;
#ifdef USE_FOO
  v += SQR(uA);
#else
  v += 100.0;
#endif
#if defined( USE_BAR ) || ( STEPS > 2 )
  v += float(STEPS);
#endif
#ifndef USE_BAR
  v *= 2.0;
#endif
#if __VERSION__ == 300
  v += 1.0;
#endif
#ifdef GL_ES
  v += 0.5;
#endif
  mediump float m = v;
  outColor = vec4(uB * m, vUv.x);
}
