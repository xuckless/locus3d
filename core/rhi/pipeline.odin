// RHI render pipelines: the full fixed-function state as plain values (vertex inputs, raster, blend, depth/stencil,
// multisample) and its one translation into a WebGPU pipeline. The renderer builds these from tables, never from wgpu.
package rhi

import "vendor:wgpu"

Vertex_Format :: enum u32 {
	Float32,
	Float32x2,
	Float32x3,
	Float32x4,
	Unorm8x2,
	Unorm8x4,
	Snorm8x2,
	Snorm8x4,
	Unorm16x2,
	Unorm16x4,
	Snorm16x2,
	Snorm16x4,
}

VERTEX_FORMAT :: [Vertex_Format]wgpu.VertexFormat {
	.Float32   = .Float32,
	.Float32x2 = .Float32x2,
	.Float32x3 = .Float32x3,
	.Float32x4 = .Float32x4,
	.Unorm8x2  = .Unorm8x2,
	.Unorm8x4  = .Unorm8x4,
	.Snorm8x2  = .Snorm8x2,
	.Snorm8x4  = .Snorm8x4,
	.Unorm16x2 = .Unorm16x2,
	.Unorm16x4 = .Unorm16x4,
	.Snorm16x2 = .Snorm16x2,
	.Snorm16x4 = .Snorm16x4,
}

VERTEX_FORMAT_BYTES :: [Vertex_Format]u32 {
	.Float32   = 4,
	.Float32x2 = 8,
	.Float32x3 = 12,
	.Float32x4 = 16,
	.Unorm8x2  = 2,
	.Unorm8x4  = 4,
	.Snorm8x2  = 2,
	.Snorm8x4  = 4,
	.Unorm16x2 = 4,
	.Unorm16x4 = 8,
	.Snorm16x2 = 4,
	.Snorm16x4 = 8,
}

Index_Format :: enum u32 {
	Uint16,
	Uint32,
}

INDEX_FORMAT :: [Index_Format]wgpu.IndexFormat {
	.Uint16 = .Uint16,
	.Uint32 = .Uint32,
}

INDEX_FORMAT_BYTES :: [Index_Format]u32 {
	.Uint16 = 2,
	.Uint32 = 4,
}

// One vertex buffer slot with one attribute at offset 0 (views start at their offset through set_vertex_buffer).
// stride 0 repeats the first item for every vertex (a constant default attribute).
// 4-byte fields only (part of hashed pipeline keys).
Vertex_Input :: struct {
	location: u32,
	stride:   u32,
	format:   Vertex_Format,
}

Cull :: enum u32 {
	None,
	Front,
	Back,
}

Front_Face :: enum u32 {
	CCW,
	CW,
}

Blend_Factor :: enum u32 {
	Zero,
	One,
	Src,
	One_Minus_Src,
	Src_Alpha,
	One_Minus_Src_Alpha,
	Dst,
	One_Minus_Dst,
	Dst_Alpha,
	One_Minus_Dst_Alpha,
	Src_Alpha_Saturated,
	Constant,
	One_Minus_Constant,
}

Blend_Op :: enum u32 {
	Add,
	Subtract,
	Reverse_Subtract,
	Min,
	Max,
}

Compare :: enum u32 {
	Never,
	Less,
	Equal,
	Less_Equal,
	Greater,
	Not_Equal,
	Greater_Equal,
	Always,
}

Stencil_Op :: enum u32 {
	Keep,
	Zero,
	Replace,
	Invert,
	Increment_Clamp,
	Decrement_Clamp,
	Increment_Wrap,
	Decrement_Wrap,
}

BLEND_FACTOR :: [Blend_Factor]wgpu.BlendFactor {
	.Zero                = .Zero,
	.One                 = .One,
	.Src                 = .Src,
	.One_Minus_Src       = .OneMinusSrc,
	.Src_Alpha           = .SrcAlpha,
	.One_Minus_Src_Alpha = .OneMinusSrcAlpha,
	.Dst                 = .Dst,
	.One_Minus_Dst       = .OneMinusDst,
	.Dst_Alpha           = .DstAlpha,
	.One_Minus_Dst_Alpha = .OneMinusDstAlpha,
	.Src_Alpha_Saturated = .SrcAlphaSaturated,
	.Constant            = .Constant,
	.One_Minus_Constant  = .OneMinusConstant,
}

BLEND_OP :: [Blend_Op]wgpu.BlendOperation {
	.Add              = .Add,
	.Subtract         = .Subtract,
	.Reverse_Subtract = .ReverseSubtract,
	.Min              = .Min,
	.Max              = .Max,
}

COMPARE :: [Compare]wgpu.CompareFunction {
	.Never         = .Never,
	.Less          = .Less,
	.Equal         = .Equal,
	.Less_Equal    = .LessEqual,
	.Greater       = .Greater,
	.Not_Equal     = .NotEqual,
	.Greater_Equal = .GreaterEqual,
	.Always        = .Always,
}

STENCIL_OP :: [Stencil_Op]wgpu.StencilOperation {
	.Keep            = .Keep,
	.Zero            = .Zero,
	.Replace         = .Replace,
	.Invert          = .Invert,
	.Increment_Clamp = .IncrementClamp,
	.Decrement_Clamp = .DecrementClamp,
	.Increment_Wrap  = .IncrementWrap,
	.Decrement_Wrap  = .DecrementWrap,
}

CULL :: [Cull]wgpu.CullMode {
	.None  = .None,
	.Front = .Front,
	.Back  = .Back,
}

FRONT_FACE :: [Front_Face]wgpu.FrontFace {
	.CCW = .CCW,
	.CW  = .CW,
}

Blend_Component :: struct {
	src: Blend_Factor,
	dst: Blend_Factor,
	op:  Blend_Op,
}

// Blending off when !enabled (the components are then ignored). 4-byte fields only: these sit in hashed cache keys.
Blend :: struct {
	enabled: b32,
	color:   Blend_Component,
	alpha:   Blend_Component,
}

Stencil :: struct {
	enabled:    b32,
	compare:    Compare,
	fail:       Stencil_Op,
	depth_fail: Stencil_Op,
	pass:       Stencil_Op,
	read_mask:  u32,
	write_mask: u32,
}

// A pipeline-overridable WGSL constant (`override` declaration) and its value for this pipeline.
Constant :: struct {
	key:   string,
	value: f64,
}

MAX_VERTEX_INPUTS :: 4
MAX_CONSTANTS :: 16

Pipeline_Desc :: struct {
	shader:            Shader,
	layout:            Pipeline_Layout,
	constants:         []Constant,
	inputs:            []Vertex_Input,
	cull:              Cull,
	front_face:        Front_Face,
	color_format:      Texture_Format,
	blend:             Blend,
	color_write:       bool,
	depth_format:      Texture_Format, // None: no depth attachment
	depth_write:       bool,
	depth_compare:     Compare,
	depth_bias:        i32,
	depth_bias_slope:  f32,
	stencil:           Stencil,
	samples:           u32,
	alpha_to_coverage: bool,
}

Pipeline :: distinct wgpu.RenderPipeline

// Entry points are always `vs` and `fs`.
create_pipeline :: proc "contextless" (d: ^Device, desc: ^Pipeline_Desc) -> Pipeline {
	formats := VERTEX_FORMAT
	factors := BLEND_FACTOR
	ops := BLEND_OP
	compares := COMPARE
	stencil_ops := STENCIL_OP
	culls := CULL
	faces := FRONT_FACE

	constants: [MAX_CONSTANTS]wgpu.ConstantEntry
	for c, i in desc.constants do constants[i] = {key = c.key, value = c.value}
	attributes: [MAX_VERTEX_INPUTS]wgpu.VertexAttribute
	buffers: [MAX_VERTEX_INPUTS]wgpu.VertexBufferLayout
	for input, i in desc.inputs {
		attributes[i] = {format = formats[input.format], offset = 0, shaderLocation = input.location}
		buffers[i] = {stepMode = .Vertex, arrayStride = u64(input.stride), attributeCount = 1, attributes = &attributes[i]}
	}
	component :: proc "contextless" (c: Blend_Component, factors: [Blend_Factor]wgpu.BlendFactor, ops: [Blend_Op]wgpu.BlendOperation) -> wgpu.BlendComponent {
		return {operation = ops[c.op], srcFactor = factors[c.src], dstFactor = factors[c.dst]}
	}
	blend := wgpu.BlendState{color = component(desc.blend.color, factors, ops), alpha = component(desc.blend.alpha, factors, ops)}
	target := wgpu.ColorTargetState{
		format    = texture_format(d, desc.color_format),
		blend     = &blend if desc.blend.enabled else nil,
		writeMask = wgpu.ColorWriteMaskFlags_All if desc.color_write else {},
	}
	fragment := wgpu.FragmentState{module = wgpu.ShaderModule(desc.shader), entryPoint = "fs", constantCount = uint(len(desc.constants)), constants = &constants[0], targetCount = 1, targets = &target}
	face := wgpu.StencilFaceState{compare = .Always, failOp = .Keep, depthFailOp = .Keep, passOp = .Keep}
	if desc.stencil.enabled {
		s := desc.stencil
		face = {compare = compares[s.compare], failOp = stencil_ops[s.fail], depthFailOp = stencil_ops[s.depth_fail], passOp = stencil_ops[s.pass]}
	}
	depth := wgpu.DepthStencilState{
		format              = texture_format(d, desc.depth_format),
		depthWriteEnabled   = .True if desc.depth_write else .False,
		depthCompare        = compares[desc.depth_compare],
		stencilFront        = face,
		stencilBack         = face,
		stencilReadMask     = desc.stencil.read_mask if desc.stencil.enabled else 0xFFFFFFFF,
		stencilWriteMask    = desc.stencil.write_mask if desc.stencil.enabled else 0,
		depthBias           = desc.depth_bias,
		depthBiasSlopeScale = desc.depth_bias_slope,
	}
	return Pipeline(wgpu.DeviceCreateRenderPipeline(d.device, &{
		layout       = wgpu.PipelineLayout(desc.layout),
		vertex       = {module = wgpu.ShaderModule(desc.shader), entryPoint = "vs", constantCount = uint(len(desc.constants)), constants = &constants[0], bufferCount = uint(len(desc.inputs)), buffers = &buffers[0]},
		primitive    = {topology = .TriangleList, frontFace = faces[desc.front_face], cullMode = culls[desc.cull]},
		depthStencil = &depth if desc.depth_format != .None else nil,
		multisample  = {count = desc.samples, mask = 0xFFFFFFFF, alphaToCoverageEnabled = b32(desc.alpha_to_coverage)},
		fragment     = &fragment,
	}))
}

release_pipeline :: proc "contextless" (p: Pipeline) {
	if p != nil do wgpu.RenderPipelineRelease(wgpu.RenderPipeline(p))
}
