// Material record -> fixed-function pipeline state, as declarative tables: three's WebGLState.setMaterial/setBlending
// and WebGPUPipelineUtils (_getBlending, _getDepthCompare, _getPrimitiveState, stencil), which agree on all of these.
package render

import "../abi"
import "../rhi"

// The fixed-function part of a pipeline key. 4-byte fields only (hashed bytewise).
Raster_State :: struct {
	cull:              rhi.Cull,
	front_face:        rhi.Front_Face,
	blend:             rhi.Blend,
	color_write:       b32,
	depth_write:       b32,
	depth_compare:     rhi.Compare,
	depth_bias:        i32,
	depth_bias_slope:  f32,
	stencil:           rhi.Stencil,
	alpha_to_coverage: b32,
}

DEPTH_FUNC :: [abi.Depth_Func]rhi.Compare {
	.Never         = .Never,
	.Always        = .Always,
	.Less          = .Less,
	.Less_Equal    = .Less_Equal,
	.Equal         = .Equal,
	.Greater_Equal = .Greater_Equal,
	.Greater       = .Greater,
	.Not_Equal     = .Not_Equal,
}

// three's ReversedDepthFuncs (src/utils.js).
REVERSED_DEPTH_FUNC :: [abi.Depth_Func]abi.Depth_Func {
	.Never         = .Never,
	.Always        = .Always,
	.Less          = .Greater,
	.Less_Equal    = .Greater_Equal,
	.Equal         = .Equal,
	.Greater_Equal = .Less_Equal,
	.Greater       = .Less,
	.Not_Equal     = .Not_Equal,
}

STENCIL_FUNC :: #sparse[abi.Stencil_Func]rhi.Compare {
	.Never         = .Never,
	.Less          = .Less,
	.Equal         = .Equal,
	.Less_Equal    = .Less_Equal,
	.Greater       = .Greater,
	.Not_Equal     = .Not_Equal,
	.Greater_Equal = .Greater_Equal,
	.Always        = .Always,
}

STENCIL_OP :: #sparse[abi.Stencil_Op]rhi.Stencil_Op {
	.Zero           = .Zero,
	.Invert         = .Invert,
	.Keep           = .Keep,
	.Replace        = .Replace,
	.Increment      = .Increment_Clamp,
	.Decrement      = .Decrement_Clamp,
	.Increment_Wrap = .Increment_Wrap,
	.Decrement_Wrap = .Decrement_Wrap,
}

BLEND_FACTOR :: #sparse[abi.Blend_Factor]rhi.Blend_Factor {
	.Zero                     = .Zero,
	.One                      = .One,
	.Src_Color                = .Src,
	.One_Minus_Src_Color      = .One_Minus_Src,
	.Src_Alpha                = .Src_Alpha,
	.One_Minus_Src_Alpha      = .One_Minus_Src_Alpha,
	.Dst_Alpha                = .Dst_Alpha,
	.One_Minus_Dst_Alpha      = .One_Minus_Dst_Alpha,
	.Dst_Color                = .Dst,
	.One_Minus_Dst_Color      = .One_Minus_Dst,
	.Src_Alpha_Saturate       = .Src_Alpha_Saturated,
	.Constant_Color           = .Constant,
	.One_Minus_Constant_Color = .One_Minus_Constant,
	// WebGPU has no separate constant alpha: the blend constant's alpha channel is used (as three/webgpu maps it).
	.Constant_Alpha           = .Constant,
	.One_Minus_Constant_Alpha = .One_Minus_Constant,
}

BLEND_EQUATION :: #sparse[abi.Blend_Equation]rhi.Blend_Op {
	.Add              = .Add,
	.Subtract         = .Subtract,
	.Reverse_Subtract = .Reverse_Subtract,
	.Min              = .Min,
	.Max              = .Max,
}

@(private)
add :: proc "contextless" (cs, cd, as, ad: rhi.Blend_Factor) -> rhi.Blend {
	return {enabled = true, color = {src = cs, dst = cd, op = .Add}, alpha = {src = as, dst = ad, op = .Add}}
}

// Blend state of the predefined modes, by premultipliedAlpha. three reports Subtractive and Multiply without
// premultipliedAlpha as errors and leaves the previous state; we draw them unblended.
BLENDING :: [2][abi.Blending]rhi.Blend {
	0 = {
		.No          = {},
		.Normal      = {enabled = true, color = {src = .Src_Alpha, dst = .One_Minus_Src_Alpha, op = .Add}, alpha = {src = .One, dst = .One_Minus_Src_Alpha, op = .Add}},
		.Additive    = {enabled = true, color = {src = .Src_Alpha, dst = .One, op = .Add}, alpha = {src = .One, dst = .One, op = .Add}},
		.Subtractive = {},
		.Multiply    = {},
		.Custom      = {},
	},
	1 = {
		.No          = {},
		.Normal      = {enabled = true, color = {src = .One, dst = .One_Minus_Src_Alpha, op = .Add}, alpha = {src = .One, dst = .One_Minus_Src_Alpha, op = .Add}},
		.Additive    = {enabled = true, color = {src = .One, dst = .One, op = .Add}, alpha = {src = .One, dst = .One, op = .Add}},
		.Subtractive = {enabled = true, color = {src = .Zero, dst = .One_Minus_Src, op = .Add}, alpha = {src = .Zero, dst = .One, op = .Add}},
		.Multiply    = {enabled = true, color = {src = .Dst, dst = .One_Minus_Src_Alpha, op = .Add}, alpha = {src = .Zero, dst = .One, op = .Add}},
		.Custom      = {},
	},
}

CULL :: [abi.Side]rhi.Cull {
	.Front  = .Back,
	.Back   = .Back, // with the front face flipped
	.Double = .None,
}

@(private)
has :: #force_inline proc "contextless" (m: ^abi.Material_Record, f: abi.Material_Flag) -> bool {
	return m.flags & u32(f) != 0
}

// The state of drawing material `m` with `side` (the material's side, or one pass of the two-pass transparent
// double-sided draw), for an object whose world matrix mirrors (`front_face_cw`).
raster_state :: proc "contextless" (m: ^abi.Material_Record, side: abi.Side, front_face_cw: bool, rules: ^Facade_Rules, reversed_depth: bool, samples: u32) -> (s: Raster_State) {
	culls := CULL
	s.cull = culls[side]
	flip := side == .Back
	if front_face_cw do flip = !flip
	s.front_face = .CW if flip else .CCW

	// setMaterial: NormalBlending without transparent is NoBlending.
	if m.blending == .Custom {
		factors := BLEND_FACTOR
		equations := BLEND_EQUATION
		s.blend = {
			enabled = true,
			color   = {src = factors[m.blend_src], dst = factors[m.blend_dst], op = equations[m.blend_equation]},
			alpha   = {src = factors[m.blend_src_alpha], dst = factors[m.blend_dst_alpha], op = equations[m.blend_equation_alpha]},
		}
	} else if !(m.blending == .Normal && !has(m, .Transparent)) {
		table := BLENDING
		s.blend = table[1 if has(m, .Premultiplied_Alpha) else 0][m.blending]
	}
	s.color_write = b32(has(m, .Color_Write))

	funcs := DEPTH_FUNC
	reversed := REVERSED_DEPTH_FUNC
	if has(m, .Depth_Test) {
		s.depth_compare = funcs[reversed[m.depth_func] if reversed_depth else m.depth_func]
		s.depth_write = b32(has(m, .Depth_Write))
	} else {
		s.depth_compare = .Always
		s.depth_write = b32(has(m, .Depth_Write) && rules.depth_write_untested)
	}
	if has(m, .Polygon_Offset) {
		s.depth_bias, s.depth_bias_slope = i32(m.polygon_offset_units), m.polygon_offset_factor
	}
	if has(m, .Stencil_Write) {
		compares := STENCIL_FUNC
		ops := STENCIL_OP
		s.stencil = {
			enabled    = true,
			compare    = compares[m.stencil_func],
			fail       = ops[m.stencil_fail],
			depth_fail = ops[m.stencil_zfail],
			pass       = ops[m.stencil_zpass],
			read_mask  = m.stencil_func_mask,
			write_mask = m.stencil_write_mask,
		}
	}
	s.alpha_to_coverage = b32(has(m, .Alpha_To_Coverage) && samples > 1)
	return
}
