// RHI resources on WebGPU: buffers, textures (render targets), shader modules, bind group layouts and bind groups.
package rhi

import "vendor:wgpu"

Buffer :: distinct wgpu.Buffer

Buffer_Kind :: enum u32 {
	Vertex,
	Uniform,
	Storage,
	Geometry, // attribute data: bound as vertex or index buffer, whichever the geometry uses it as
}

// Buffer usages per kind, declared once.
BUFFER_USAGE :: [Buffer_Kind]wgpu.BufferUsageFlags {
	.Vertex   = {.Vertex, .CopyDst},
	.Uniform  = {.Uniform, .CopyDst},
	.Storage  = {.Storage, .CopyDst},
	.Geometry = {.Vertex, .Index, .CopyDst},
}

create_buffer :: proc "contextless" (d: ^Device, kind: Buffer_Kind, size: u64) -> Buffer {
	usage := BUFFER_USAGE
	return Buffer(wgpu.DeviceCreateBuffer(d.device, &{usage = usage[kind], size = max((size + 3) &~ 3, 4)}))
}

write_buffer :: proc "contextless" (d: ^Device, b: Buffer, offset: u64, data: rawptr, size: u64) {
	wgpu.QueueWriteBuffer(d.queue, wgpu.Buffer(b), offset, data, uint((size + 3) &~ 3))
}

release_buffer :: proc "contextless" (b: Buffer) {
	if b != nil do wgpu.BufferRelease(wgpu.Buffer(b))
}

// Render-target formats. `Surface` is the canvas format the device picked.
Texture_Format :: enum u32 {
	None,
	Surface,
	RGBA16_Float,
	Depth24_Plus,
	Depth24_Plus_Stencil8,
	Depth32_Float,
}

texture_format :: proc "contextless" (d: ^Device, f: Texture_Format) -> wgpu.TextureFormat {
	switch f {
	case .None: return .Undefined
	case .Surface: return d.format
	case .RGBA16_Float: return .RGBA16Float
	case .Depth24_Plus: return .Depth24Plus
	case .Depth24_Plus_Stencil8: return .Depth24PlusStencil8
	case .Depth32_Float: return .Depth32Float
	}
	return .Undefined
}

View :: distinct wgpu.TextureView

// A 2D render target; `sampled` targets can also be bound for textureLoad (single-sample only).
Texture :: struct {
	texture: wgpu.Texture,
	view:    View,
	format:  Texture_Format,
	width:   u32,
	height:  u32,
	samples: u32,
}

create_texture :: proc "contextless" (d: ^Device, format: Texture_Format, width, height, samples: u32, sampled: bool) -> Texture {
	usage: wgpu.TextureUsageFlags = {.RenderAttachment}
	if sampled do usage += {.TextureBinding}
	t := wgpu.DeviceCreateTexture(d.device, &{
		usage         = usage,
		dimension     = ._2D,
		size          = {width, height, 1},
		format        = texture_format(d, format),
		mipLevelCount = 1,
		sampleCount   = samples,
	})
	return {texture = t, view = View(wgpu.TextureCreateView(t)), format = format, width = width, height = height, samples = samples}
}

release_texture :: proc "contextless" (t: ^Texture) {
	if t.view != nil do wgpu.TextureViewRelease(wgpu.TextureView(t.view))
	if t.texture != nil {
		wgpu.TextureDestroy(t.texture)
		wgpu.TextureRelease(t.texture)
	}
	t^ = {}
}

Shader :: distinct wgpu.ShaderModule

create_shader :: proc "contextless" (d: ^Device, wgsl: string) -> Shader {
	source := wgpu.ShaderSourceWGSL{chain = {sType = .ShaderSourceWGSL}, code = wgsl}
	return Shader(wgpu.DeviceCreateShaderModule(d.device, &{nextInChain = &source}))
}

// What one binding of a bind group layout holds.
Bind_Kind :: enum u32 {
	Uniform,
	Uniform_Dynamic, // bound once, offset per draw
	Storage_Read,
	Texture_Unfilterable, // texture_2d<f32> read with textureLoad
}

Bind_Layout_Entry :: struct {
	binding:  u32,
	kind:     Bind_Kind,
	vertex:   bool,
	fragment: bool,
	min_size: u64,
}

Bind_Layout :: distinct wgpu.BindGroupLayout

MAX_BIND_ENTRIES :: 8

create_bind_layout :: proc "contextless" (d: ^Device, entries: []Bind_Layout_Entry) -> Bind_Layout {
	out: [MAX_BIND_ENTRIES]wgpu.BindGroupLayoutEntry
	for e, i in entries {
		w := &out[i]
		w.binding = e.binding
		if e.vertex do w.visibility += {.Vertex}
		if e.fragment do w.visibility += {.Fragment}
		switch e.kind {
		case .Uniform: w.buffer = {type = .Uniform, minBindingSize = e.min_size}
		case .Uniform_Dynamic: w.buffer = {type = .Uniform, hasDynamicOffset = true, minBindingSize = e.min_size}
		case .Storage_Read: w.buffer = {type = .ReadOnlyStorage, minBindingSize = e.min_size}
		case .Texture_Unfilterable: w.texture = {sampleType = .UnfilterableFloat, viewDimension = ._2D}
		}
	}
	return Bind_Layout(wgpu.DeviceCreateBindGroupLayout(d.device, &{entryCount = uint(len(entries)), entries = &out[0]}))
}

// One resource of a bind group: a buffer range, or a texture view.
Bind_Resource :: struct {
	binding: u32,
	buffer:  Buffer,
	offset:  u64,
	size:    u64,
	view:    View,
}

Bind_Group :: distinct wgpu.BindGroup

create_bind_group :: proc "contextless" (d: ^Device, layout: Bind_Layout, resources: []Bind_Resource) -> Bind_Group {
	out: [MAX_BIND_ENTRIES]wgpu.BindGroupEntry
	for r, i in resources {
		out[i] = {binding = r.binding, buffer = wgpu.Buffer(r.buffer), offset = r.offset, size = r.size, textureView = wgpu.TextureView(r.view)}
	}
	return Bind_Group(wgpu.DeviceCreateBindGroup(d.device, &{layout = wgpu.BindGroupLayout(layout), entryCount = uint(len(resources)), entries = &out[0]}))
}

release_bind_group :: proc "contextless" (g: Bind_Group) {
	if g != nil do wgpu.BindGroupRelease(wgpu.BindGroup(g))
}

Pipeline_Layout :: distinct wgpu.PipelineLayout

create_pipeline_layout :: proc "contextless" (d: ^Device, layouts: []Bind_Layout) -> Pipeline_Layout {
	return Pipeline_Layout(wgpu.DeviceCreatePipelineLayout(d.device, &{bindGroupLayoutCount = uint(len(layouts)), bindGroupLayouts = (^wgpu.BindGroupLayout)(raw_data(layouts))}))
}
