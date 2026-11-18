// Declared variant keys of the built-in shaders: which material, geometry and frame features select which pipeline
// constants (three's program parameters / #defines). A Variant is part of the pipeline cache key.
package shaderlib

import "../../abi"

Fog :: enum u32 {
	None   = 0,
	Linear = 1,
	Exp2   = 2,
}

// Everything that changes the shader of a built-in material. Plain u32/bool fields so keys compare and hash bytewise.
Variant :: struct {
	kind:                  abi.Material_Kind,
	vertex_color_channels: u32, // 0 (no vertexColors), 3 (USE_COLOR), 4 (USE_COLOR_ALPHA: color itemSize 4)
	fog:                   Fog, // USE_FOG + FOG_EXP2: material.fog and scene.fog
	alpha_test:            b32, // USE_ALPHATEST
	alpha_to_coverage:     b32, // ALPHA_TO_COVERAGE
	alpha_test_inclusive:  b32, // three/webgpu discards at alpha <= alphaTest
	opaque:                b32, // OPAQUE
	output_srgb:           b32, // colorspace_fragment converts (WebGLRenderer to the canvas)
	premultiplied_alpha:   b32, // PREMULTIPLIED_ALPHA
}

// WGSL module per material kind (nil: the kind has no shader yet).
MODULES :: [abi.Material_Kind]string {
	.Unsupported = "",
	.Basic       = MESHBASIC_WGSL,
}

CONSTANT_COUNT :: 8

// The override constants of a variant, in the order COMMON_OVERRIDES declares them.
constants :: proc "contextless" (v: Variant) -> [CONSTANT_COUNT]struct { key: string, value: f64 } {
	b :: proc "contextless" (x: b32) -> f64 { return 1 if x else 0 }
	return {
		{"FOG_KIND", f64(v.fog)},
		{"USE_ALPHATEST", b(v.alpha_test)},
		{"ALPHA_TO_COVERAGE", b(v.alpha_to_coverage)},
		{"ALPHATEST_INCLUSIVE", b(v.alpha_test_inclusive)},
		{"OPAQUE", b(v.opaque)},
		{"OUTPUT_SRGB", b(v.output_srgb)},
		{"PREMULTIPLIED_ALPHA", b(v.premultiplied_alpha)},
		{"VERTEX_COLOR_CHANNELS", f64(v.vertex_color_channels)},
	}
}
