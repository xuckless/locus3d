// Where three's two renderers differ for the same scene, as one table: the facade (Frame_Record.facade) picks a row.
package render

import "../abi"
import "../drawlist"

Facade_Rules :: struct {
	// Opaque sort keys (WebGLRenderLists vs common/RenderList).
	opaque_sort:          drawlist.Opaque_Sort,
	// sRGB output through a linear RGBA16F framebuffer and an output pass (three/webgpu's frame buffer target), instead
	// of converting in each fragment shader before blending (WebGLRenderer).
	linear_framebuffer:   bool,
	// depthTest false still writes depth when depthWrite is on (WebGPU pipelines); GL disables both.
	depth_write_untested: bool,
	// Node materials discard at alpha <= alphaTest; WebGL programs at alpha < alphaTest.
	alpha_test_inclusive: bool,
	// WebGLRenderer.clear honours the scissor test; three/webgpu clears through the load op (whole target).
	scissored_clear:      bool,
	// vertexColors without a color attribute: GL reads the disabled attribute (0, 0, 0, 1); node materials skip it.
	missing_color_black:  bool,
}

FACADES :: [abi.Facade]Facade_Rules {
	.WebGL = {opaque_sort = .WebGL, linear_framebuffer = false, depth_write_untested = false, alpha_test_inclusive = false, scissored_clear = true, missing_color_black = true},
	.WebGPU = {opaque_sort = .WebGPU, linear_framebuffer = true, depth_write_untested = true, alpha_test_inclusive = true, scissored_clear = false, missing_color_black = false},
}
