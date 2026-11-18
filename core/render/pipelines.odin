// Uniform layouts (mirroring shaderlib.BINDINGS), the shared bind group layouts, and the pipeline cache keyed
// declaratively by (material variant, vertex layout, fixed-function state, target formats).
package render

import "../abi"
import "../rhi"
import "shaderlib"

// shaderlib `Frame`.
Frame_Uniform :: struct {
	projection: [16]f32,
	fog_color:  [4]f32,
	fog:        [4]f32, // near, far, density
}

// shaderlib `Material`, one per material slot at MATERIAL_STRIDE (dynamic uniform offsets are 256-aligned).
Material_Uniform :: struct {
	diffuse: [4]f32, // rgb, opacity
	params:  [4]f32, // alphaTest
}

MATERIAL_STRIDE :: 256

// shaderlib `Object`.
Object_Uniform :: struct {
	model_view: [16]f32,
}

// Everything a pipeline depends on. 4-byte fields only (map keys are hashed bytewise).
Pipeline_Key :: struct {
	variant:      shaderlib.Variant,
	inputs:       [rhi.MAX_VERTEX_INPUTS]rhi.Vertex_Input,
	input_count:  u32,
	raster:       Raster_State,
	color_format: rhi.Texture_Format,
	depth_format: rhi.Texture_Format,
	samples:      u32,
}

// Shared layouts and shader modules, created once.
Layouts :: struct {
	frame:     rhi.Bind_Layout, // group 0
	material:  rhi.Bind_Layout, // group 1
	object:    rhi.Bind_Layout, // group 2
	materials: rhi.Pipeline_Layout,
	shaders:   [abi.Material_Kind]rhi.Shader,
	// Full-screen passes: one texture (output) or one uniform (clear).
	texture:   rhi.Bind_Layout,
	uniform:   rhi.Bind_Layout,
	output:    rhi.Pipeline_Layout,
	clear:     rhi.Pipeline_Layout,
	output_shader: rhi.Shader,
	clear_shader:  rhi.Shader,
}

create_layouts :: proc "contextless" (d: ^rhi.Device) -> (l: Layouts) {
	frame := [1]rhi.Bind_Layout_Entry{{binding = 0, kind = .Uniform, vertex = true, fragment = true, min_size = size_of(Frame_Uniform)}}
	material := [1]rhi.Bind_Layout_Entry{{binding = 0, kind = .Uniform_Dynamic, vertex = true, fragment = true, min_size = size_of(Material_Uniform)}}
	object := [1]rhi.Bind_Layout_Entry{{binding = 0, kind = .Storage_Read, vertex = true}}
	texture := [1]rhi.Bind_Layout_Entry{{binding = 0, kind = .Texture_Unfilterable, fragment = true}}
	uniform := [1]rhi.Bind_Layout_Entry{{binding = 0, kind = .Uniform, fragment = true, min_size = 16}}
	l.frame = rhi.create_bind_layout(d, frame[:])
	l.material = rhi.create_bind_layout(d, material[:])
	l.object = rhi.create_bind_layout(d, object[:])
	l.texture = rhi.create_bind_layout(d, texture[:])
	l.uniform = rhi.create_bind_layout(d, uniform[:])
	groups := [3]rhi.Bind_Layout{l.frame, l.material, l.object}
	l.materials = rhi.create_pipeline_layout(d, groups[:])
	one := [1]rhi.Bind_Layout{l.texture}
	l.output = rhi.create_pipeline_layout(d, one[:])
	one = {l.uniform}
	l.clear = rhi.create_pipeline_layout(d, one[:])
	modules := shaderlib.MODULES
	for kind in abi.Material_Kind {
		if modules[kind] != "" do l.shaders[kind] = rhi.create_shader(d, modules[kind])
	}
	l.output_shader = rhi.create_shader(d, shaderlib.OUTPUT_WGSL)
	l.clear_shader = rhi.create_shader(d, shaderlib.CLEAR_WGSL)
	return
}

// The material pipeline for `key`, created on first use.
material_pipeline :: proc(cache: ^map[Pipeline_Key]rhi.Pipeline, d: ^rhi.Device, l: ^Layouts, key: ^Pipeline_Key) -> rhi.Pipeline {
	if p, ok := cache[key^]; ok do return p
	values := shaderlib.constants(key.variant)
	constants: [shaderlib.CONSTANT_COUNT]rhi.Constant
	for v, i in values do constants[i] = {key = v.key, value = v.value}
	desc := rhi.Pipeline_Desc{
		shader            = l.shaders[key.variant.kind],
		layout            = l.materials,
		constants         = constants[:],
		inputs            = key.inputs[:key.input_count],
		cull              = key.raster.cull,
		front_face        = key.raster.front_face,
		color_format      = key.color_format,
		blend             = key.raster.blend,
		color_write       = bool(key.raster.color_write),
		depth_format      = key.depth_format,
		depth_write       = bool(key.raster.depth_write),
		depth_compare     = key.raster.depth_compare,
		depth_bias        = key.raster.depth_bias,
		depth_bias_slope  = key.raster.depth_bias_slope,
		stencil           = key.raster.stencil,
		samples           = key.samples,
		alpha_to_coverage = bool(key.raster.alpha_to_coverage),
	}
	p := rhi.create_pipeline(d, &desc)
	cache[key^] = p
	return p
}

// A full-screen pass pipeline (output transform or scissored clear) for one target configuration.
Pass_Key :: struct {
	output:       b32, // true: output transform, false: clear
	srgb:         b32,
	color_format: rhi.Texture_Format,
	depth_format: rhi.Texture_Format,
	samples:      u32,
	clear_depth:  f32,
}

pass_pipeline :: proc(cache: ^map[Pass_Key]rhi.Pipeline, d: ^rhi.Device, l: ^Layouts, key: Pass_Key) -> rhi.Pipeline {
	if p, ok := cache[key]; ok do return p
	constants := [2]rhi.Constant{{"CLEAR_DEPTH", f64(key.clear_depth)}, {"OUTPUT_SRGB", 1 if key.srgb else 0}}
	desc := rhi.Pipeline_Desc{
		shader        = l.output_shader if key.output else l.clear_shader,
		layout        = l.output if key.output else l.clear,
		constants     = constants[:2 if key.output else 1],
		color_format  = key.color_format,
		color_write   = true,
		depth_format  = key.depth_format,
		depth_compare = .Always,
		samples       = key.samples,
	}
	p := rhi.create_pipeline(d, &desc)
	cache[key] = p
	return p
}
