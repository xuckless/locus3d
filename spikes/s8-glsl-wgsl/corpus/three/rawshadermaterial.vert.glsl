#version 300 es
#define SHADER_TYPE RawShaderMaterial
#define SHADER_NAME 
in vec3 position; in vec2 uv; uniform mat4 modelViewMatrix; uniform mat4 projectionMatrix; uniform float uTime; out vec2 vUv;
void main(){ vUv = uv; vec3 p = position; p.y += sin(p.x*4.0+uTime)*0.1; gl_Position = projectionMatrix*modelViewMatrix*vec4(p,1.0); }