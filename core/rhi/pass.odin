// RHI frame encoding: one command encoder per frame over the acquired surface texture, render passes into it or into
// render targets, and the draw-time state of a pass.
package rhi

import "vendor:wgpu"

// One frame's encoder and the surface texture it ends up in.
Frame :: struct {
	encoder: wgpu.CommandEncoder,
	surface: wgpu.Texture,
	view:    View, // the surface texture
}

begin_frame :: proc "contextless" (d: ^Device) -> (f: Frame, ok: bool) {
	if d.phase != .Ready || d.surface_width == 0 do return {}, false
	st := wgpu.SurfaceGetCurrentTexture(d.surface)
	if st.texture == nil do return {}, false
	f.surface = st.texture
	f.view = View(wgpu.TextureCreateView(st.texture))
	f.encoder = wgpu.DeviceCreateCommandEncoder(d.device, nil)
	return f, true
}

// Submits the frame; the surface presents when the engine thread yields.
end_frame :: proc "contextless" (d: ^Device, f: ^Frame) {
	cmd := wgpu.CommandEncoderFinish(f.encoder, nil)
	commands := [1]wgpu.CommandBuffer{cmd}
	wgpu.QueueSubmit(d.queue, commands[:])
	wgpu.CommandBufferRelease(cmd)
	wgpu.CommandEncoderRelease(f.encoder)
	wgpu.TextureViewRelease(wgpu.TextureView(f.view))
	wgpu.TextureRelease(f.surface)
}

Load :: enum u32 {
	Clear,
	Load,
}

// Attachments of one pass. `resolve` (optional) receives the multisampled color at the end of the pass.
Pass_Desc :: struct {
	color:         View,
	resolve:       View,
	color_load:    Load,
	clear_color:   [4]f32,
	depth:         View, // nil: no depth attachment
	depth_load:    Load,
	clear_depth:   f32,
	stencil:       bool, // the depth attachment has stencil
	stencil_load:  Load,
	clear_stencil: u32,
}

Pass :: struct {
	pass: wgpu.RenderPassEncoder,
}

begin_pass :: proc "contextless" (f: ^Frame, desc: ^Pass_Desc) -> Pass {
	load :: proc "contextless" (l: Load) -> wgpu.LoadOp { return .Clear if l == .Clear else .Load }
	c := desc.clear_color
	color := wgpu.RenderPassColorAttachment{
		view          = wgpu.TextureView(desc.color),
		depthSlice    = wgpu.DEPTH_SLICE_UNDEFINED,
		resolveTarget = wgpu.TextureView(desc.resolve),
		loadOp        = load(desc.color_load),
		storeOp       = .Store,
		clearValue    = {f64(c.r), f64(c.g), f64(c.b), f64(c.a)},
	}
	depth := wgpu.RenderPassDepthStencilAttachment{
		view            = wgpu.TextureView(desc.depth),
		depthLoadOp     = load(desc.depth_load),
		depthStoreOp    = .Store,
		depthClearValue = desc.clear_depth,
	}
	if desc.stencil {
		depth.stencilLoadOp, depth.stencilStoreOp, depth.stencilClearValue = load(desc.stencil_load), .Store, desc.clear_stencil
	}
	return {pass = wgpu.CommandEncoderBeginRenderPass(f.encoder, &{
		colorAttachmentCount   = 1,
		colorAttachments       = &color,
		depthStencilAttachment = &depth if desc.depth != nil else nil,
	})}
}

end_pass :: proc "contextless" (p: ^Pass) {
	wgpu.RenderPassEncoderEnd(p.pass)
	wgpu.RenderPassEncoderRelease(p.pass)
}

set_pipeline :: proc "contextless" (p: ^Pass, pipeline: Pipeline) {
	wgpu.RenderPassEncoderSetPipeline(p.pass, wgpu.RenderPipeline(pipeline))
}

// Binds group `index`; `dynamic_offset` is used when the layout's binding is Uniform_Dynamic.
set_bind_group :: proc "contextless" (p: ^Pass, index: u32, group: Bind_Group, dynamic_offset: Maybe(u32) = nil) {
	if offset, ok := dynamic_offset.?; ok {
		offsets := [1]u32{offset}
		wgpu.RawRenderPassEncoderSetBindGroup(p.pass, index, wgpu.BindGroup(group), 1, &offsets[0])
	} else {
		wgpu.RawRenderPassEncoderSetBindGroup(p.pass, index, wgpu.BindGroup(group), 0, nil)
	}
}

set_viewport :: proc "contextless" (p: ^Pass, x, y, width, height: f32) {
	wgpu.RenderPassEncoderSetViewport(p.pass, x, y, width, height, 0, 1)
}

set_scissor :: proc "contextless" (p: ^Pass, x, y, width, height: u32) {
	wgpu.RenderPassEncoderSetScissorRect(p.pass, x, y, width, height)
}

set_stencil_reference :: proc "contextless" (p: ^Pass, reference: u32) {
	wgpu.RenderPassEncoderSetStencilReference(p.pass, reference)
}

set_blend_constant :: proc "contextless" (p: ^Pass, c: [4]f32) {
	color := wgpu.Color{f64(c.r), f64(c.g), f64(c.b), f64(c.a)}
	wgpu.RenderPassEncoderSetBlendConstant(p.pass, &color)
}

// Binds `size` bytes of `vertices` from byte `offset` (a multiple of 4) to vertex buffer slot `slot`.
set_vertex_buffer :: proc "contextless" (p: ^Pass, slot: u32, vertices: Buffer, offset: u64, size: u64) {
	wgpu.RenderPassEncoderSetVertexBuffer(p.pass, slot, wgpu.Buffer(vertices), offset, size)
}

// Binds the first `size` bytes of `indices` as the index buffer for draw_indexed.
set_index_buffer :: proc "contextless" (p: ^Pass, indices: Buffer, format: Index_Format, size: u64) {
	formats := INDEX_FORMAT
	wgpu.RenderPassEncoderSetIndexBuffer(p.pass, wgpu.Buffer(indices), formats[format], 0, size)
}

draw :: proc "contextless" (p: ^Pass, vertex_count: u32, instance_count: u32, first_vertex: u32, first_instance: u32) {
	wgpu.RenderPassEncoderDraw(p.pass, vertex_count, instance_count, first_vertex, first_instance)
}

draw_indexed :: proc "contextless" (p: ^Pass, index_count: u32, instance_count: u32, first_index: u32, first_instance: u32) {
	wgpu.RenderPassEncoderDrawIndexed(p.pass, index_count, instance_count, first_index, 0, first_instance)
}
