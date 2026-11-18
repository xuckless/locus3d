// Full-screen passes: three/webgpu's output color transform (RenderOutputNode: linear framebuffer -> canvas, sRGB OETF
// between unpremultiply and premultiply, NoToneMapping) and a scissored clear (WebGLRenderer.clear honours the scissor test; a WebGPU load-op clear cannot).
package shaderlib

// Fullscreen triangle shared by both passes.
@(private)
FULLSCREEN_VERTEX :: `
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
	let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
	return vec4f(uv * 2.0 - 1.0, CLEAR_DEPTH, 1.0);
}
`

OUTPUT_WGSL :: `
override CLEAR_DEPTH: f32 = 0.0;
override OUTPUT_SRGB: bool = true;
@group(0) @binding(0) var source: texture_2d<f32>;
` + COLORSPACE_PARS_FRAGMENT + FULLSCREEN_VERTEX + `
// RenderOutputNode with premultipliedAlpha (its default): clamp alpha, unpremultiply, convert, premultiply again in
// the output color space.
@fragment fn fs(@builtin(position) p: vec4f) -> @location(0) vec4f {
	let texel = textureLoad(source, vec2i(p.xy), 0);
	let a = clamp(texel.a, 0.0, 1.0);
	if (a == 0.0) { return vec4f(0.0); }
	var color = vec4f(texel.rgb / a, a);
	if (OUTPUT_SRGB) { color = sRGBTransferOETF(color); }
	return vec4f(color.rgb * a, a);
}
`

// The clear color comes in the Frame uniform's slot of a tiny uniform (rgba); depth via the CLEAR_DEPTH constant.
CLEAR_WGSL :: `
override CLEAR_DEPTH: f32 = 1.0;
@group(0) @binding(0) var<uniform> clear_color: vec4f;
` + FULLSCREEN_VERTEX + `
@fragment fn fs() -> @location(0) vec4f { return clear_color; }
`
