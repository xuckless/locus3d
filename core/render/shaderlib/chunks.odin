// WGSL counterparts of three's ShaderChunk, one constant per chunk under three's chunk name, plus the bind group
// declarations every built-in material shares. Translated from three.js r187 src/renderers/shaders/ShaderChunk/*.glsl.js.
//
// Bind groups (the same for every built-in material, so later materials only add bindings):
//   group 0  per frame:    Frame uniform (projection, fog); lights and environment go here later
//   group 1  per material: Material uniform at a dynamic offset; textures and samplers go here later
//   group 2  per object:   storage array of Object (model-view), indexed by instance_index
// Feature switches are WGSL `override` constants (three's #defines); variant.odin declares which exist.
package shaderlib

// Uniform and storage layouts; core/render/uniforms.odin mirrors them.
BINDINGS :: `
struct Frame {
	projection: mat4x4f,
	fog_color: vec4f,
	fog: vec4f, // near, far, density
};
struct Material {
	diffuse: vec4f, // rgb, opacity
	params: vec4f, // alphaTest
};
struct Object {
	model_view: mat4x4f,
};
@group(0) @binding(0) var<uniform> frame: Frame;
@group(1) @binding(0) var<uniform> material: Material;
@group(2) @binding(0) var<storage, read> objects: array<Object>;
`

// colorspace_pars_fragment: sRGBTransferOETF.
COLORSPACE_PARS_FRAGMENT :: `
fn sRGBTransferOETF(value: vec4f) -> vec4f {
	// GLSL mix() with a bvec selects, so this is select().
	return vec4f(select(pow(value.rgb, vec3f(0.41666)) * 1.055 - vec3f(0.055), value.rgb * 12.92, value.rgb <= vec3f(0.0031308)), value.a);
}
`

// fog_fragment (FOG_KIND: 1 = Fog, 2 = FogExp2); mixes in whatever space gl_FragColor is in at that point.
FOG_FRAGMENT :: `
fn fog_fragment(color: vec4f, fog_depth: f32) -> vec4f {
	var fog_factor = 0.0;
	if (FOG_KIND == 2u) {
		fog_factor = 1.0 - exp(-frame.fog.z * frame.fog.z * fog_depth * fog_depth);
	} else {
		fog_factor = smoothstep(frame.fog.x, frame.fog.y, fog_depth);
	}
	return vec4f(mix(color.rgb, frame.fog_color.rgb, fog_factor), color.a);
}
`

// alphatest_fragment (USE_ALPHATEST, ALPHA_TO_COVERAGE). Returns the new alpha; discards like three. three/webgpu's
// node materials discard at alpha <= alphaTest (ALPHATEST_INCLUSIVE), WebGLRenderer's programs at alpha < alphaTest.
ALPHATEST_FRAGMENT :: `
fn alphatest_fragment(alpha: f32) -> f32 {
	var a = alpha;
	if (USE_ALPHATEST) {
		if (ALPHA_TO_COVERAGE) {
			a = smoothstep(material.params.x, material.params.x + fwidth(a), a);
			if (a == 0.0 || (ALPHATEST_INCLUSIVE && a <= 0.0)) { discard; }
		} else if (a < material.params.x || (ALPHATEST_INCLUSIVE && a <= material.params.x)) {
			discard;
		}
	}
	return a;
}
`

// The output tail three's fragment shaders share: opaque_fragment, (tonemapping_fragment: NoToneMapping only),
// colorspace_fragment, fog_fragment, premultiplied_alpha_fragment.
OUTPUT_FRAGMENT :: `
fn output_fragment(outgoing_light: vec3f, alpha: f32, fog_depth: f32) -> vec4f {
	var color = vec4f(outgoing_light, select(alpha, 1.0, OPAQUE));
	if (OUTPUT_SRGB) { color = sRGBTransferOETF(color); }
	if (FOG_KIND != 0u) { color = fog_fragment(color, fog_depth); }
	if (PREMULTIPLIED_ALPHA) { color = vec4f(color.rgb * color.a, color.a); }
	return color;
}
`

// Override constants shared by every material shader (values per pipeline: variant.odin).
COMMON_OVERRIDES :: `
override FOG_KIND: u32 = 0u;
override USE_ALPHATEST: bool = false;
override ALPHA_TO_COVERAGE: bool = false;
override ALPHATEST_INCLUSIVE: bool = false;
override OPAQUE: bool = false;
override OUTPUT_SRGB: bool = false;
override PREMULTIPLIED_ALPHA: bool = false;
override VERTEX_COLOR_CHANNELS: u32 = 0u;
`
