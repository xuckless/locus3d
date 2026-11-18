// Geometry on the GPU: one GPU buffer per attribute slot, written from the upload entries of each applied commit
// (main staged the bytes, see js/src/runtime/uploads.ts), and how a geometry record resolves into one draw.
// A geometry whose attributes are missing at the expected generation (released by dispose() or collection) is skipped
// and requested from main through the geometry request ring, once per record revision.
package render

import "base:intrinsics"
import "base:runtime"
import "../abi"
import "../drawlist"
import "../rhi"
import "../scene"

// The GPU copy of one attribute slot's data source.
Gpu_Buffer :: struct {
	buffer:     rhi.Buffer,
	generation: u32, // slot generation the buffer belongs to
	size:       u32, // bytes
}

// Vertex formats per ABI value (None = not drawable yet).
VERTEX_FORMAT :: [abi.Vertex_Format]Maybe(rhi.Vertex_Format) {
	.None      = nil,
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

INDEX_FORMAT :: [abi.Index_Format]Maybe(rhi.Index_Format) {
	.None   = nil,
	.Uint16 = .Uint16,
	.Uint32 = .Uint32,
}

// Applies the upload entries of commit buffer `b` (owned by the engine while this runs) in order, then empties its
// upload list and staging. Entries for slots beyond the pool or with a stale generation are skipped. Without a ready
// device the entries are dropped (the runtime only starts once the device is ready).
apply_uploads :: proc(r: ^Renderer, d: ^rhi.Device, pools: ^abi.Pools, buf: ^abi.Commit_Buffer, b: u32, allocator: runtime.Allocator) {
	defer buf.upload_count, buf.staging_used = 0, 0
	if d.phase != .Ready do return
	context.allocator = allocator
	slots := int(scene.chunk_count(pools, .Attribute)) * abi.CHUNK_SLOTS
	if len(r.buffers) < slots do resize(&r.buffers, slots)
	kind := abi.Pool_Kind(u32(abi.Pool_Kind.Upload_List_0) + b)
	n := min(buf.upload_count, scene.chunk_count(pools, kind) * abi.UPLOAD_LIST_CHUNK)
	for i in 0 ..< n {
		list := (^abi.Upload_List_Chunk)(scene.chunk_address(pools, kind, i / abi.UPLOAD_LIST_CHUNK))
		e := &list.entries[i % abi.UPLOAD_LIST_CHUNK]
		if e.attribute == 0 || int(e.attribute) > len(r.buffers) do continue
		gb := &r.buffers[e.attribute - 1]
		switch e.op {
		case .None:
		case .Release:
			if gb.generation == e.generation {
				rhi.release_buffer(gb.buffer)
				gb^ = {}
			}
		case .Write:
			if gb.buffer == nil || gb.generation != e.generation || gb.size != e.buffer_size {
				rhi.release_buffer(gb.buffer)
				gb^ = {buffer = rhi.create_buffer(d, .Geometry, u64(e.buffer_size)), generation = e.generation, size = e.buffer_size}
			}
			if u64(e.dst_offset) + u64(e.size) <= u64(gb.size) {
				rhi.write_buffer(d, gb.buffer, u64(e.dst_offset), rawptr(uintptr(e.src)), u64(e.size))
			}
		}
	}
}

// One vertex buffer slot of a draw: a view of an attribute's GPU buffer and the pipeline input reading it.
Vertex_Binding :: struct {
	buffer: rhi.Buffer,
	offset: u64,
	size:   u64,
	input:  rhi.Vertex_Input,
}

// One resolved draw: vertex inputs (slot i = inputs[i]), the optional index buffer and the element range.
Geometry_Draw :: struct {
	vertices:       [rhi.MAX_VERTEX_INPUTS]Vertex_Binding,
	input_count:    u32,
	color_channels: u32, // 0 without vertexColors, else 3 or 4 (USE_COLOR_ALPHA)
	indices:        rhi.Buffer, // nil: non-indexed
	index_format:   rhi.Index_Format,
	index_size:     u64,
	range:          drawlist.Draw_Range,
}

Resolve :: enum u8 {
	Draw,
	Skip, // nothing to draw (three draws nothing either, or the format is not supported yet)
	Missing, // an attribute is not on the GPU at the expected generation: ask main for the geometry again
}

// Binds vertex view `view` at shader `location`. Returns the items the GPU buffer holds (the last one needs only its
// own format bytes), or ok = false when the attribute is missing or not drawable.
@(private)
bind_view :: proc "contextless" (r: ^Renderer, pools: ^abi.Pools, view: ^abi.Vertex_View, location: u32, out: ^Vertex_Binding) -> (items: u64, result: Resolve) {
	formats := VERTEX_FORMAT
	_, gb, ok := attribute(r, pools, view.attribute, view.generation)
	if !ok do return 0, .Missing
	format, format_ok := formats[view.format].?
	if !format_ok || view.stride == 0 || view.offset % 4 != 0 do return 0, .Skip
	bytes := rhi.VERTEX_FORMAT_BYTES
	if u64(gb.size) < u64(view.offset) + u64(bytes[format]) do return 0, .Skip
	out^ = {buffer = gb.buffer, offset = u64(view.offset), size = u64(gb.size) - u64(view.offset), input = {location = location, stride = view.stride, format = format}}
	return (out.size - u64(bytes[format])) / u64(view.stride) + 1, .Draw
}

// Resolves the geometry of `item` into a draw with a position input and a color input: the geometry's colors when
// `color` (vertexColors) and it has them, else the constant (0, 0, 0, 1) a disabled GL attribute reads, which only
// `missing_color_black` facades multiply in (WebGL; node materials skip vertex colors without the attribute). Three's draw range over
// index.count (or position.count), clamped to what the GPU buffers hold so a stale count can never read out of bounds.
resolve :: proc "contextless" (r: ^Renderer, pools: ^abi.Pools, g: ^abi.Geometry_Record, item: ^drawlist.Item, color, missing_color_black: bool) -> (draw: Geometry_Draw, result: Resolve) {
	index_formats := INDEX_FORMAT
	position_view := &g.attributes[abi.Vertex_Attribute.Position]
	position, _, _ := attribute(r, pools, position_view.attribute, position_view.generation)
	gpu_vertices, pos_result := bind_view(r, pools, position_view, u32(abi.Vertex_Attribute.Position), &draw.vertices[0])
	if pos_result != .Draw do return {}, pos_result
	// The color input always exists (WGSL reads it statically); without vertexColors it is the constant default.
	draw.vertices[1] = {buffer = r.default_color, offset = 0, size = 16, input = {location = u32(abi.Vertex_Attribute.Color), stride = 0, format = .Float32x4}}
	draw.input_count = 2
	if color {
		color_view := &g.attributes[abi.Vertex_Attribute.Color]
		if missing_color_black do draw.color_channels = 3
		if color_view.attribute != 0 {
			binding: Vertex_Binding
			items, color_result := bind_view(r, pools, color_view, u32(abi.Vertex_Attribute.Color), &binding)
			if color_result == .Missing do return {}, .Missing
			if color_result == .Draw {
				draw.vertices[1] = binding
				gpu_vertices = min(gpu_vertices, items)
				draw.color_channels = 4 if color_view.item_size == 4 else 3
			}
		}
	}
	data_count := position.count
	gpu_limit := f64(gpu_vertices)
	if g.index != 0 {
		index, index_buffer, index_ok := attribute(r, pools, g.index, g.index_generation)
		if !index_ok do return {}, .Missing
		index_format, index_format_ok := index_formats[g.index_format].?
		if !index_format_ok do return {}, .Skip
		index_bytes := rhi.INDEX_FORMAT_BYTES
		draw.indices, draw.index_format, draw.index_size = index_buffer.buffer, index_format, u64(index_buffer.size)
		data_count = index.count
		gpu_limit = f64(u64(index_buffer.size) / u64(index_bytes[index_format]))
	}
	range, ok := drawlist.draw_range(g, item, data_count)
	if !ok || range.count == 0 do return {}, .Skip
	end := min(u64(range.first) + u64(range.count), u64(gpu_limit))
	if end <= u64(range.first) do return {}, .Skip
	draw.range = {first = range.first, count = u32(end - u64(range.first))}
	return draw, .Draw
}

// The render record and GPU buffer of attribute `h`, if both are at `generation`.
@(private)
attribute :: proc "contextless" (r: ^Renderer, pools: ^abi.Pools, h: u32, generation: u32) -> (^abi.Attribute_Record, ^Gpu_Buffer, bool) {
	rec := drawlist.attribute(pools, scene.Handle(h))
	if rec == nil || rec.generation != generation || int(h) > len(r.buffers) do return nil, nil, false
	gb := &r.buffers[h - 1]
	if gb.buffer == nil || gb.generation != generation do return nil, nil, false
	return rec, gb, true
}

// Asks main to rewrite geometry `h` (record revision `revision`), once per revision. False if the ring is full (the
// next frame asks again).
request_geometry :: proc "contextless" (r: ^Renderer, ring: ^abi.Geometry_Requests, h: scene.Handle, revision: u32) -> bool {
	slot := int(h) - 1
	if slot >= len(r.requested) || r.requested[slot] == revision + 1 do return true
	head := intrinsics.atomic_load(&ring.head)
	if head - intrinsics.atomic_load(&ring.tail) >= abi.GEOMETRY_REQUEST_CAPACITY do return false
	ring.handles[head % abi.GEOMETRY_REQUEST_CAPACITY] = u32(h)
	intrinsics.atomic_store(&ring.head, head + 1)
	r.requested[slot] = revision + 1
	return true
}

// Live GPU buffers (test probe for the recycle tests).
live_buffers :: proc "contextless" (r: ^Renderer) -> (n: u32) {
	for gb in r.buffers {
		if gb.buffer != nil do n += 1
	}
	return n
}
