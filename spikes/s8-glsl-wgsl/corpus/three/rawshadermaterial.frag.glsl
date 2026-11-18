#version 300 es
#define SHADER_TYPE RawShaderMaterial
#define SHADER_NAME 
precision highp float; uniform sampler2D uMap; uniform float uTime; in vec2 vUv; out vec4 outColor;
void main(){ outColor = texture(uMap, vUv)*(0.5+0.5*sin(uTime)); }