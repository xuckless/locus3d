// The renderer core: one frame from the render copies. Builds and sorts the render list (core/drawlist), turns its
// items into draws (three's renderObject: scene.overrideMaterial, the two-pass transparent double-sided draw),
// merges consecutive identical draws into instanced draws (same order, so the same pixels), and encodes the scene pass
// (clear, viewport, scissor, per-draw pipeline from the cache) and, for three/webgpu's sRGB output, the output pass.
// Reads only the render copies (engine-owned) and the GPU buffers of the attributes they reference.
package render

import "base:runtime"
import "../abi"
import "../drawlist"
import "../rhi"
import "../scene"
import "shaderlib"

// One draw of the frame: an item drawn with `material` and `side`, for `count` consecutive instances.
Draw :: struct {
	item:     u32,
	material: scene.Handle,
	side:     abi.Side,
	first:    u32, // first instance (index into the object storage buffer)
	count:    u32,
}

// three's renderer.info.render of the newest frame.
Frame_Stats :: struct {
	calls:     u32,
	triangles: f64,
}

// Renderer resources, created on the first frame after the device is ready; capacities grow, never per frame.
Renderer :: struct {
	created:           bool,
	layouts:           Layouts,
	pipelines:         map[Pipeline_Key]rhi.Pipeline,
	passes:            map[Pass_Key]rhi.Pipeline,
	frame_uniform:     rhi.Buffer,
	frame_group:       rhi.Bind_Group,
	clear_uniform:     rhi.Buffer,
	clear_group:       rhi.Bind_Group,
	materials:         rhi.Buffer,
	material_group:    rhi.Bind_Group,
	material_capacity: int,
	// Per material slot: record revision + 1 of the uniform on the GPU (0 = never written).
	material_revision: [dynamic]u32,
	objects:           rhi.Buffer,
	object_group:      rhi.Bind_Group,
	object_capacity:   int,
	instances:         [dynamic]Object_Uniform, // draw order
	draws:             [dynamic]Draw,
	default_color:     rhi.Buffer, // (0, 0, 0, 1): what a missing color attribute reads
	targets:           Targets,
	list:              drawlist.Render_List,
	stats:             Frame_Stats,
	// GPU buffers by attribute slot (geometry.odin), and per geometry slot the record revision last requested + 1.
	buffers:           [dynamic]Gpu_Buffer,
	requested:         [dynamic]u32,
}

DEFAULT_COLOR := [4]f32{0, 0, 0, 1}

// Draws one frame. `allocator` is used only when capacities grow. Returns false when nothing could be drawn
// (device not ready, no surface size).
render_frame :: proc(r: ^Renderer, d: ^rhi.Device, pools: ^abi.Pools, g: ^scene.Graph, f: ^abi.Frame_Record, requests: ^abi.Geometry_Requests, allocator: runtime.Allocator) -> bool {
	if d.phase != .Ready do return false
	context.allocator = allocator
	facades := FACADES
	rules := facades[f.facade]
	rhi.ensure_surface(d, f.width, f.height, .Premultiplied if f.alpha_mode == .Premultiplied else .Opaque)
	if !r.created do create(r, d)
	ensure_targets(&r.targets, d, &r.layouts, target_desc(f, &rules))
	if geometries := int(scene.chunk_count(pools, .Geometry)) * abi.CHUNK_SLOTS; len(r.requested) < geometries do resize(&r.requested, geometries)
	ensure_list(r, int(g.extra_count) * abi.CHUNK_SLOTS)
	ensure_materials(r, d, int(scene.chunk_count(pools, .Material)) * abi.CHUNK_SLOTS)

	r.list.count, r.list.counts = 0, {}
	cam := scene.render_node(pools, scene.Handle(f.camera))
	if cam != nil && cam.kind != .None && cam.generation == f.camera_generation && f.scene != 0 {
		view := drawlist.make_view(f, rules.opaque_sort)
		drawlist.build(&r.list, pools, g, f, &view)
	}
	if r.list.overflow > 0 do ensure_list(r, len(r.list.items) + 2 * r.list.overflow) // drawn completely from the next frame on
	build_draws(r, pools, f)
	write_frame_uniform(r, d, f)
	ensure_objects(r, d, len(r.instances))
	if len(r.instances) > 0 do rhi.write_buffer(d, r.objects, 0, raw_data(r.instances), u64(len(r.instances)) * size_of(Object_Uniform))

	fr, ok := rhi.begin_frame(d)
	if !ok do return false
	encode_scene(r, d, pools, f, &rules, &fr, requests)
	if r.targets.desc.linear do encode_output(r, d, f, &fr)
	rhi.end_frame(d, &fr)
	return true
}

@(private)
create :: proc(r: ^Renderer, d: ^rhi.Device) {
	r.layouts = create_layouts(d)
	r.pipelines = make(map[Pipeline_Key]rhi.Pipeline)
	r.passes = make(map[Pass_Key]rhi.Pipeline)
	r.frame_uniform = rhi.create_buffer(d, .Uniform, size_of(Frame_Uniform))
	frame := [1]rhi.Bind_Resource{{binding = 0, buffer = r.frame_uniform, size = size_of(Frame_Uniform)}}
	r.frame_group = rhi.create_bind_group(d, r.layouts.frame, frame[:])
	r.clear_uniform = rhi.create_buffer(d, .Uniform, 16)
	clear := [1]rhi.Bind_Resource{{binding = 0, buffer = r.clear_uniform, size = 16}}
	r.clear_group = rhi.create_bind_group(d, r.layouts.uniform, clear[:])
	r.default_color = rhi.create_buffer(d, .Vertex, 16)
	rhi.write_buffer(d, r.default_color, 0, &DEFAULT_COLOR, 16)
	r.created = true
}

// Render-list storage for at least `items` items.
@(private)
ensure_list :: proc(r: ^Renderer, items: int) {
	if items <= len(r.list.items) do return
	capacity := max(items, abi.CHUNK_SLOTS)
	delete(r.list.items)
	delete(r.list.scratch)
	r.list.items = make([]drawlist.Item, capacity)
	r.list.scratch = make([]u32, capacity)
	for kind in drawlist.List_Kind {
		delete(r.list.order[kind])
		r.list.order[kind] = make([]u32, capacity)
	}
}

// The material uniform buffer (one 256-byte block per material slot) and its bind group.
@(private)
ensure_materials :: proc(r: ^Renderer, d: ^rhi.Device, slots: int) {
	if slots <= r.material_capacity do return
	rhi.release_bind_group(r.material_group)
	rhi.release_buffer(r.materials)
	r.materials = rhi.create_buffer(d, .Uniform, u64(slots) * MATERIAL_STRIDE)
	resources := [1]rhi.Bind_Resource{{binding = 0, buffer = r.materials, size = size_of(Material_Uniform)}}
	r.material_group = rhi.create_bind_group(d, r.layouts.material, resources[:])
	r.material_capacity = slots
	resize(&r.material_revision, slots)
	for &v in r.material_revision do v = 0 // new buffer: every uniform is written again
}

@(private)
ensure_objects :: proc(r: ^Renderer, d: ^rhi.Device, count: int) {
	if count <= r.object_capacity && r.object_group != nil do return
	capacity := max(count, abi.CHUNK_SLOTS, 2 * r.object_capacity)
	rhi.release_bind_group(r.object_group)
	rhi.release_buffer(r.objects)
	size := u64(capacity) * size_of(Object_Uniform)
	r.objects = rhi.create_buffer(d, .Storage, size)
	resources := [1]rhi.Bind_Resource{{binding = 0, buffer = r.objects, size = size}}
	r.object_group = rhi.create_bind_group(d, r.layouts.object, resources[:])
	r.object_capacity = capacity
}

// The material an item is drawn with: scene.overrideMaterial where the item's material allows it (renderObjects).
@(private)
draw_material :: proc "contextless" (pools: ^abi.Pools, f: ^abi.Frame_Record, item: ^drawlist.Item) -> scene.Handle {
	if f.override_material == 0 do return item.material
	m := drawlist.material(pools, item.material)
	if m == nil || m.flags & u32(abi.Material_Flag.Allow_Override) == 0 do return item.material
	return scene.Handle(f.override_material)
}

// Opaque, transmissive, transparent items in sorted order -> draws and the instance array in draw order.
@(private)
build_draws :: proc(r: ^Renderer, pools: ^abi.Pools, f: ^abi.Frame_Record) {
	clear(&r.draws)
	clear(&r.instances)
	for kind in drawlist.List_Kind {
		for index in r.list.order[kind][:r.list.counts[kind]] {
			item := &r.list.items[index]
			mh := draw_material(pools, f, item)
			m := drawlist.material(pools, mh)
			if m == nil do continue
			two_pass := m.flags & u32(abi.Material_Flag.Transparent) != 0 && m.side == .Double && m.flags & u32(abi.Material_Flag.Force_Single_Pass) == 0
			if two_pass {
				add_draw(r, index, mh, .Back)
				add_draw(r, index, mh, .Front)
			} else {
				add_draw(r, index, mh, m.side)
			}
		}
	}
}

@(private)
add_draw :: proc(r: ^Renderer, index: u32, material: scene.Handle, side: abi.Side) {
	item := &r.list.items[index]
	append(&r.instances, Object_Uniform{model_view = item.model_view})
	if n := len(r.draws); n > 0 {
		last := &r.draws[n - 1]
		prev := &r.list.items[last.item]
		if last.material == material && last.side == side && prev.geometry == item.geometry && prev.has_group == item.has_group &&
		   prev.group_start == item.group_start && prev.group_count == item.group_count && prev.front_face_cw == item.front_face_cw {
			last.count += 1
			return
		}
	}
	append(&r.draws, Draw{item = index, material = material, side = side, first = u32(len(r.instances) - 1), count = 1})
}

// Camera projection to WebGPU clip space: a WebGL-convention matrix (z in [-w, w]) gets z' = (z + w) / 2, computed in
// Real; reversed-depth matrices are already [0, 1] in both conventions. Fog parameters as three's fog uniforms.
@(private)
write_frame_uniform :: proc "contextless" (r: ^Renderer, d: ^rhi.Device, f: ^abi.Frame_Record) {
	p := f.projection
	if f.coordinate_system == .WebGL && f.flags & u32(abi.Frame_Flag.Reversed_Depth) == 0 {
		for c in 0 ..< 4 do p[c * 4 + 2] = 0.5 * p[c * 4 + 2] + 0.5 * p[c * 4 + 3]
	}
	u: Frame_Uniform
	for k in 0 ..< 16 do u.projection[k] = f32(p[k])
	u.fog_color = f.fog_color
	u.fog = f.fog_params
	rhi.write_buffer(d, r.frame_uniform, 0, &u, size_of(Frame_Uniform))
}

// Writes the uniforms of a material whose record changed since its last upload.
@(private)
upload_material :: proc "contextless" (r: ^Renderer, d: ^rhi.Device, h: scene.Handle, m: ^abi.Material_Record) {
	slot := int(h) - 1
	if slot >= len(r.material_revision) || r.material_revision[slot] == m.revision + 1 do return
	u := Material_Uniform{diffuse = m.color, params = {m.alpha_test, 0, 0, 0}}
	rhi.write_buffer(d, r.materials, u64(slot) * MATERIAL_STRIDE, &u, size_of(Material_Uniform))
	r.material_revision[slot] = m.revision + 1
}

// The shader variant of drawing `m` with a geometry whose color input has `color_channels` (0 = not asked for).
@(private)
variant_of :: proc "contextless" (m: ^abi.Material_Record, f: ^abi.Frame_Record, rules: ^Facade_Rules, linear: bool, color_channels: u32) -> shaderlib.Variant {
	has :: proc "contextless" (m: ^abi.Material_Record, flag: abi.Material_Flag) -> b32 { return b32(m.flags & u32(flag) != 0) }
	fog := shaderlib.Fog.None
	if has(m, .Variant_Fog) do fog = shaderlib.Fog(f.fog)
	return {
		kind                  = m.kind,
		vertex_color_channels = color_channels,
		fog                   = fog,
		alpha_test            = has(m, .Variant_Alpha_Test),
		alpha_to_coverage     = has(m, .Variant_Alpha_To_Coverage),
		alpha_test_inclusive  = b32(rules.alpha_test_inclusive),
		opaque                = has(m, .Variant_Opaque),
		output_srgb           = b32(!linear && f.output == .SRGB),
		premultiplied_alpha   = has(m, .Variant_Premultiplied_Alpha),
	}
}

// Clamps a device-pixel rectangle to the target (WebGPU rejects scissors outside it).
@(private)
clamp_rect :: proc "contextless" (rect: [4]f32, width, height: u32) -> (x, y, w, h: u32) {
	x0 := clamp(rect[0], 0, f32(width))
	y0 := clamp(rect[1], 0, f32(height))
	x1 := clamp(rect[0] + rect[2], x0, f32(width))
	y1 := clamp(rect[1] + rect[3], y0, f32(height))
	return u32(x0), u32(y0), u32(x1) - u32(x0), u32(y1) - u32(y0)
}

@(private)
encode_scene :: proc(r: ^Renderer, d: ^rhi.Device, pools: ^abi.Pools, f: ^abi.Frame_Record, rules: ^Facade_Rules, fr: ^rhi.Frame, requests: ^abi.Geometry_Requests) {
	t := &r.targets
	color, resolve_view, depth := scene_attachments(t, fr.view)
	clear_color := f.flags & u32(abi.Frame_Flag.Clear_Color) != 0
	scissor_test := f.flags & u32(abi.Frame_Flag.Scissor_Test) != 0
	sx, sy, sw, sh := clamp_rect(f.scissor, f.width, f.height)
	if !scissor_test do sx, sy, sw, sh = 0, 0, f.width, f.height
	partial := scissor_test && (sx != 0 || sy != 0 || sw != f.width || sh != f.height)
	quad_clear := clear_color && partial && rules.scissored_clear
	// Each frame starts from a fresh drawing buffer (transparent black, depth and stencil at their clear values),
	// as a canvas without preserveDrawingBuffer does.
	desc := rhi.Pass_Desc{
		color         = color,
		resolve       = resolve_view,
		color_load    = .Clear,
		clear_color   = f.clear_color if clear_color && !quad_clear else {0, 0, 0, 0},
		depth         = depth,
		depth_load    = .Clear,
		clear_depth   = f.clear_depth,
		stencil       = t.desc.depth_format == .Depth24_Plus_Stencil8,
		stencil_load  = .Clear,
		clear_stencil = f.clear_stencil,
	}
	pass := rhi.begin_pass(fr, &desc)
	defer rhi.end_pass(&pass)
	format := scene_format(t)
	rhi.set_scissor(&pass, sx, sy, sw, sh)
	if quad_clear {
		rhi.write_buffer(d, r.clear_uniform, 0, &f.clear_color, 16)
		rhi.set_pipeline(&pass, pass_pipeline(&r.passes, d, &r.layouts, {output = false, color_format = format, depth_format = t.desc.depth_format, samples = t.desc.samples, clear_depth = f.clear_depth}))
		rhi.set_bind_group(&pass, 0, r.clear_group)
		rhi.draw(&pass, 3, 1, 0, 0)
	}
	v := f.viewport
	rhi.set_viewport(&pass, v[0], v[1], v[2], v[3])

	r.stats = {}
	reversed := f.flags & u32(abi.Frame_Flag.Reversed_Depth) != 0
	bound_material := scene.Handle(0)
	current: rhi.Pipeline
	groups_bound := false
	for &dr in r.draws {
		item := &r.list.items[dr.item]
		m := drawlist.material(pools, dr.material)
		geo := drawlist.geometry(pools, item.geometry)
		if m.kind == .Unsupported do continue
		vertex_colors := m.flags & u32(abi.Material_Flag.Variant_Vertex_Colors) != 0
		draw, result := resolve(r, pools, geo, item, vertex_colors, rules.missing_color_black)
		switch result {
		case .Skip: continue
		case .Missing:
			request_geometry(r, requests, item.geometry, geo.revision)
			continue
		case .Draw:
		}
		key := Pipeline_Key{
			variant      = variant_of(m, f, rules, t.desc.linear, draw.color_channels),
			input_count  = draw.input_count,
			raster       = raster_state(m, dr.side, item.front_face_cw, rules, reversed, t.desc.samples),
			color_format = format,
			depth_format = t.desc.depth_format,
			samples      = t.desc.samples,
		}
		for i in 0 ..< draw.input_count do key.inputs[i] = draw.vertices[i].input
		pipeline := material_pipeline(&r.pipelines, d, &r.layouts, &key)
		if pipeline != current {
			rhi.set_pipeline(&pass, pipeline)
			current = pipeline
		}
		if !groups_bound {
			rhi.set_bind_group(&pass, 0, r.frame_group)
			rhi.set_bind_group(&pass, 2, r.object_group)
			groups_bound = true
		}
		if dr.material != bound_material {
			upload_material(r, d, dr.material, m)
			rhi.set_bind_group(&pass, 1, r.material_group, u32(int(dr.material) - 1) * MATERIAL_STRIDE)
			bound_material = dr.material
		}
		if key.raster.stencil.enabled do rhi.set_stencil_reference(&pass, m.stencil_ref)
		if m.blending == .Custom do rhi.set_blend_constant(&pass, m.blend_color)
		for i in 0 ..< draw.input_count {
			vb := &draw.vertices[i]
			rhi.set_vertex_buffer(&pass, i, vb.buffer, vb.offset, vb.size)
		}
		if draw.indices == nil {
			rhi.draw(&pass, draw.range.count, dr.count, draw.range.first, dr.first)
		} else {
			rhi.set_index_buffer(&pass, draw.indices, draw.index_format, draw.index_size)
			rhi.draw_indexed(&pass, draw.range.count, dr.count, draw.range.first, dr.first)
		}
		// WebGLInfo.update: one call per object draw, triangles += instances * count / 3.
		r.stats.calls += dr.count
		r.stats.triangles += f64(dr.count) * (f64(draw.range.count) / 3)
	}
}

// three/webgpu's output pass: the linear frame buffer target to the canvas through the sRGB OETF.
@(private)
encode_output :: proc(r: ^Renderer, d: ^rhi.Device, f: ^abi.Frame_Record, fr: ^rhi.Frame) {
	// three/webgpu draws its output quad onto the canvas with the canvas viewport and scissor and without clearing,
	// so only viewport ∩ scissor is written; the rest keeps the fresh canvas (transparent black). The quad reads the
	// frame buffer at the fragment's own pixel, so the clamped viewport changes nothing inside it.
	desc := rhi.Pass_Desc{color = fr.view, color_load = .Clear}
	pass := rhi.begin_pass(fr, &desc)
	vx, vy, vw, vh := clamp_rect(f.viewport, f.width, f.height)
	rhi.set_viewport(&pass, f32(vx), f32(vy), f32(vw), f32(vh))
	if f.flags & u32(abi.Frame_Flag.Scissor_Test) != 0 {
		sx, sy, sw, sh := clamp_rect(f.scissor, f.width, f.height)
		rhi.set_scissor(&pass, sx, sy, sw, sh)
	}
	rhi.set_pipeline(&pass, pass_pipeline(&r.passes, d, &r.layouts, {output = true, srgb = true, color_format = .Surface, samples = 1}))
	rhi.set_bind_group(&pass, 0, r.targets.output)
	rhi.draw(&pass, 3, 1, 0, 0)
	rhi.end_pass(&pass)
}
