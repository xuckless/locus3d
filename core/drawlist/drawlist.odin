// Render list (GPU-free), as three's renderers build it: projectObject over the render copies (visibility, layers,
// groupOrder from Groups, frustum culling with the geometry's bounding sphere, one item per material or per geometry
// group with its material), opaque / transmissive / transparent lists, and three's painter sorts. The renderer turns
// the sorted items into draws (core/render/frame.odin).
package drawlist

import "../abi"
import "../scene"

List_Kind :: enum u8 {
	Opaque,
	Transmissive,
	Transparent,
}

// Which opaque sort the facade uses: WebGLRenderer sorts by material id between renderOrder and z, WebGPURenderer not.
Opaque_Sort :: enum u8 {
	WebGL,
	WebGPU,
}

// One render item (three's renderItem). `material` is the item's own material (it decides list and sort);
// scene.overrideMaterial replaces it only when drawn.
Item :: struct {
	object:       scene.Handle,
	geometry:     scene.Handle,
	material:     scene.Handle,
	group_order:  Real,
	render_order: Real,
	z:            Real,
	group_start:  Real,
	group_count:  Real,
	id:           u32,
	material_id:  u32,
	seq:          u32, // push order: equal keys keep it (three's sort is stable)
	list:         List_Kind,
	has_group:    bool,
	front_face_cw: bool, // negative world determinant
	model_view:   [16]f32, // inverse(camera world) x object world, computed in Real
}

// Backed by caller-owned storage (capacity grows outside the hot path), so building never allocates.
Render_List :: struct {
	items:  []Item,
	count:  int,
	// Item indices per list, in draw order after sort.
	order:  [List_Kind][]u32,
	counts: [List_Kind]int,
	// Merge-sort scratch.
	scratch: []u32,
	// Items dropped because `items` was full (the renderer grows it for the next frame).
	overflow: int,
}

// Camera-side inputs of a build.
View :: struct {
	view:         Matrix4, // camera.matrixWorldInverse
	proj_screen:  Matrix4, // projectionMatrix x matrixWorldInverse
	frustum:      Frustum,
	layers:       u32,
	reversed:     bool,
	sort_objects: bool,
	opaque_sort:  Opaque_Sort,
}

make_view :: proc "contextless" (f: ^abi.Frame_Record, opaque_sort: Opaque_Sort) -> (v: View) {
	v.view = f.view
	v.proj_screen = transform_multiply(&f.projection, &f.view)
	v.reversed = f.flags & u32(abi.Frame_Flag.Reversed_Depth) != 0
	v.frustum = frustum_from_projection(&v.proj_screen, f.coordinate_system, v.reversed)
	v.layers = f.camera_layers
	v.sort_objects = f.flags & u32(abi.Frame_Flag.Sort_Objects) != 0
	v.opaque_sort = opaque_sort
	return
}

// Rebuilds `list` from every drawable Mesh under `frame.scene`, in slot order (three's traversal order for trees
// bound in one go), then sorts it when sortObjects is set.
build :: proc "contextless" (list: ^Render_List, pools: ^abi.Pools, g: ^scene.Graph, frame: ^abi.Frame_Record, v: ^View) {
	list.count, list.overflow = 0, 0
	list.counts = {}
	root := scene.Handle(frame.scene)
	rn := scene.render_node(pools, root)
	if rn == nil || rn.kind == .None || rn.generation != frame.scene_generation do return
	for c in 0 ..< min(g.extra_count, scene.chunk_count(pools, .Object)) {
		chunk := scene.object_chunk(pools, c)
		for s in 0 ..< u32(abi.CHUNK_SLOTS) {
			o := &chunk.render.node[s]
			if o.kind != .Mesh do continue
			project_mesh(list, pools, g, v, scene.handle(c, s), o, root)
		}
	}
	if v.sort_objects do sort(list, v.opaque_sort)
}

// projectObject for one Mesh: visible chain, layers, frustum, then one item per visible (group) material.
@(private)
project_mesh :: proc "contextless" (list: ^Render_List, pools: ^abi.Pools, g: ^scene.Graph, v: ^View, h: scene.Handle, o: ^abi.Object_Node, root: scene.Handle) {
	if o.layers & v.layers == 0 do return
	group_order, ok := placement(g, pools, h, root, v.layers)
	if !ok do return
	gh := scene.Handle(o.geometry)
	geo := geometry(pools, gh)
	if geo == nil do return
	world := scene.world(g, h)
	if o.flags & u32(abi.Node_Flag.Frustum_Culled) != 0 && !intersects_bounds(&v.frustum, world, geo.bounds) do return
	z: Real = 0
	if v.sort_objects {
		p := apply_vector4(&v.proj_screen, apply_vector4(world, {geo.bounds[0], geo.bounds[1], geo.bounds[2], 1}))
		z = -p[2] if v.reversed else p[2]
	}
	base := Item{
		object = h, geometry = gh, group_order = group_order, render_order = o.render_order, z = z, id = o.id,
		front_face_cw = determinant(world) < 0,
	}
	mv := transform_multiply(&v.view, world)
	for k in 0 ..< 16 do base.model_view[k] = f32(mv[k])
	if o.flags & u32(abi.Node_Flag.Material_Array) == 0 {
		push(list, pools, base, scene.Handle(o.material))
		return
	}
	// Material array: one item per geometry group whose material exists and is visible.
	entry := scene.Handle(geo.group_list)
	for _ in 0 ..< geo.groups {
		e := list_entry(pools, entry)
		if e == nil do break
		item := base
		item.has_group, item.group_start, item.group_count = true, e.start, e.count
		push(list, pools, item, material_at(pools, scene.Handle(o.material), e.value))
		entry = scene.Handle(e.next)
	}
}

// Element `index` of a material array (List entries holding material handles); 0 if out of range.
@(private)
material_at :: proc "contextless" (pools: ^abi.Pools, first: scene.Handle, index: u32) -> scene.Handle {
	entry := first
	for _ in 0 ..< index {
		e := list_entry(pools, entry)
		if e == nil do return 0
		entry = scene.Handle(e.next)
	}
	e := list_entry(pools, entry)
	return 0 if e == nil else scene.Handle(e.value)
}

@(private)
push :: proc "contextless" (list: ^Render_List, pools: ^abi.Pools, item: Item, mh: scene.Handle) {
	m := material(pools, mh)
	if m == nil || m.flags & u32(abi.Material_Flag.Visible) == 0 do return
	if list.count >= len(list.items) {
		list.overflow += 1
		return
	}
	it := &list.items[list.count]
	it^ = item
	it.material, it.material_id, it.seq = mh, m.id, u32(list.count)
	it.list = .Transmissive if m.transmission > 0 else .Transparent if m.flags & u32(abi.Material_Flag.Transparent) != 0 else .Opaque
	list.order[it.list][list.counts[it.list]] = u32(list.count)
	list.counts[it.list] += 1
	list.count += 1
}

// Walks up from mesh `h`: whether every node on the way is visible and the chain reaches `root`, and the groupOrder
// three's projectObject hands down (renderOrder of the nearest Group ancestor passing the layers test).
@(private)
placement :: proc "contextless" (g: ^scene.Graph, pools: ^abi.Pools, h: scene.Handle, root: scene.Handle, layers: u32) -> (group_order: Real, ok: bool) {
	found := false
	cur := h
	for _ in 0 ..< scene.MAX_DEPTH {
		n := scene.render_node(pools, cur)
		if n == nil || n.kind == .None || n.flags & u32(abi.Node_Flag.Visible) == 0 do return 0, false
		if !found && cur != h && n.flags & u32(abi.Node_Flag.Group) != 0 && n.layers & layers != 0 {
			group_order, found = n.render_order, true
		}
		ex, s := scene.extra(g, cur)
		parent := ex.link[s].parent
		if parent == 0 do return group_order, cur == root
		cur = parent
	}
	return 0, false
}

// The elements (indices, or vertices when non-indexed) one draw covers: three's WebGLRenderer.renderBufferDirect
// rule, drawRange ∩ group ∩ [0, data_count), with the GL conversion of the result (NaN -> 0, truncation).
// `data_count` is index.count or position.count; ok is false when three would skip the draw.
Draw_Range :: struct {
	first: u32,
	count: u32,
}

draw_range :: proc "contextless" (g: ^abi.Geometry_Record, item: ^Item, data_count: f64) -> (r: Draw_Range, ok: bool) {
	start := g.draw_start
	end := g.draw_start + g.draw_count
	if item.has_group {
		start = js_max(start, item.group_start)
		end = js_min(end, item.group_start + item.group_count)
	}
	start = js_max(start, 0)
	end = js_min(end, data_count)
	count := end - start
	if count < 0 || count == INF do return {}, false
	return {first = gl_uint(start), count = gl_uint(count)}, true
}

INF :: f64(0h7FF0000000000000)

// Math.max / Math.min: NaN if either argument is NaN.
js_max :: proc "contextless" (a, b: f64) -> f64 { return a if a != a || a > b else b }
js_min :: proc "contextless" (a, b: f64) -> f64 { return a if a != a || a < b else b }

// WebIDL GLint conversion of a draw argument (NaN -> 0, truncation toward zero), clamped to u32.
@(private)
gl_uint :: proc "contextless" (v: f64) -> u32 {
	if v != v || v <= 0 do return 0
	if v >= f64(max(u32)) do return max(u32)
	return u32(v)
}

geometry :: proc "contextless" (pools: ^abi.Pools, h: scene.Handle) -> ^abi.Geometry_Record {
	if h == 0 do return nil
	c, s := scene.split(h)
	chunk := scene.geometry_chunk(pools, c)
	return nil if chunk == nil else &chunk.render.record[s]
}

attribute :: proc "contextless" (pools: ^abi.Pools, h: scene.Handle) -> ^abi.Attribute_Record {
	if h == 0 do return nil
	c, s := scene.split(h)
	chunk := scene.attribute_chunk(pools, c)
	return nil if chunk == nil else &chunk.render.record[s]
}

material :: proc "contextless" (pools: ^abi.Pools, h: scene.Handle) -> ^abi.Material_Record {
	if h == 0 do return nil
	c, s := scene.split(h)
	chunk := scene.material_chunk(pools, c)
	return nil if chunk == nil else &chunk.render.record[s]
}

list_entry :: proc "contextless" (pools: ^abi.Pools, h: scene.Handle) -> ^abi.List_Entry {
	if h == 0 do return nil
	c, s := scene.split(h)
	chunk := scene.list_chunk(pools, c)
	return nil if chunk == nil else &chunk.render.entry[s]
}
