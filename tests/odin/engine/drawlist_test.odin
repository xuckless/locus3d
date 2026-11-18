// Unit tests for the render list (core/drawlist): projectObject's visibility, layers and frustum rules, camera-relative
// model-view matrices, one item per geometry group for material arrays, and three's painter sorts per facade.
package engine_test

import "core:testing"
import "../../../core/abi"
import "../../../core/drawlist"
import "../../../core/scene"
import "../../../core/transform"

@(private = "file")
Lists :: struct {
	list:    drawlist.Render_List,
	backing: [4][]u32,
	items:   []drawlist.Item,
}

@(private = "file")
make_lists :: proc(n: int) -> (l: Lists) {
	l.items = make([]drawlist.Item, n)
	for &b in l.backing do b = make([]u32, n)
	l.list = {items = l.items, scratch = l.backing[3]}
	for kind in drawlist.List_Kind do l.list.order[kind] = l.backing[int(kind)]
	return
}

@(private = "file")
free_lists :: proc(l: Lists) {
	delete(l.items)
	for b in l.backing do delete(b)
}

// Orthographic projection (WebGL convention) of x, y in [-10, 10], near 0.1, far 100; camera at the origin.
@(private = "file")
ortho_frame :: proc(w: ^World, camera: u32, flags: u32 = u32(abi.Frame_Flag.Sort_Objects)) {
	p := transform.IDENTITY
	p[0], p[5] = 0.1, 0.1
	p[10] = -2.0 / 99.9
	p[14] = -100.1 / 99.9
	w.frame = {scene = 1, scene_generation = 1, camera = camera, camera_generation = 1, flags = flags, camera_layers = 1, coordinate_system = .WebGL, projection = p, view = transform.IDENTITY}
}

// Material handle `h` (slot h - 1): visible, with `id` and optionally transparent.
@(private = "file")
put_material :: proc(w: World, h: u32, id: u32, transparent := false) {
	flags := u32(abi.Material_Flag.Visible) | (u32(abi.Material_Flag.Transparent) if transparent else 0)
	scene.material_chunk(w.pools, 0).render.record[h - 1] = {kind = .Basic, flags = flags, id = id}
}

// Geometry handle 1: a unit bounding sphere at the origin.
@(private = "file")
put_geometry :: proc(w: World) {
	scene.geometry_chunk(w.pools, 0).render.record[0] = {draw_count = drawlist.INF, bounds = {0, 0, 0, 1}}
}

@(private = "file")
mesh :: proc(id: u32, material: u32, flags := AUTO, render_order: f64 = 0, layers: u32 = 1, parent: u32 = 1) -> abi.Object_Node {
	return {kind = .Mesh, generation = 1, flags = flags, parent = parent, parent_generation = 1, geometry = 1, material = material, id = id, layers = layers, render_order = render_order}
}

@(private = "file")
build :: proc(w: ^World, l: ^Lists, opaque: drawlist.Opaque_Sort) {
	view := drawlist.make_view(&w.frame, opaque)
	drawlist.build(&l.list, w.pools, w.graph, &w.frame, &view)
}

// Object ids of one list in draw order.
@(private = "file")
ids :: proc(l: ^Lists, kind: drawlist.List_Kind) -> (out: [8]u32, n: int) {
	for k in l.list.order[kind][:l.list.counts[kind]] {
		out[n] = l.list.items[k].id
		n += 1
	}
	return
}

@(test)
items_hold_camera_relative_model_view_matrices :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	put_geometry(w)
	put_material(w, 1, 1)
	far: abi.Real = 1e9
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO, layers = 1})
	put(w, 1, mesh(1, 1), {far + 0.25, 0, -5})
	put(w, 2, mesh(2, 1, AUTO ~ u32(abi.Node_Flag.Visible)), {0, 0, -5})
	put(w, 3, {kind = .Camera, generation = 1, flags = AUTO, layers = 1}, {far, 0, 0})
	commit(&w, 1, 4)
	ortho_frame(&w, 4)
	w.frame.view = transform.invert(scene.world(w.graph, 4)^)
	l := make_lists(8)
	defer free_lists(l)
	build(&w, &l, .WebGL)
	testing.expect_value(t, l.list.count, 1) // the invisible mesh is skipped
	testing.expect_value(t, l.list.items[0].model_view[12], 0.25)
	testing.expect_value(t, l.list.items[0].model_view[14], -5)
}

@(test)
sorts_follow_three_per_facade :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	put_geometry(w)
	put_material(w, 1, 1)
	put_material(w, 2, 2)
	put_material(w, 3, 3, transparent = true)
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO, layers = 1})
	put(w, 1, mesh(1, 2), {0, 0, -2}) // nearest, material id 2
	put(w, 2, mesh(2, 1), {0, 0, -50}) // far, material id 1
	put(w, 3, mesh(3, 2), {0, 0, -10})
	put(w, 4, mesh(4, 2, render_order = -1), {0, 0, -90}) // renderOrder wins over everything below it
	put(w, 5, mesh(5, 3), {0, 0, -5}) // transparent: back to front
	put(w, 6, mesh(6, 3), {0, 0, -50})
	put(w, 7, mesh(7, 3), {0, 0, -20})
	commit(&w, 1)
	ortho_frame(&w, 0)
	l := make_lists(16)
	defer free_lists(l)

	build(&w, &l, .WebGL) // groupOrder, renderOrder, material.id, z, id
	got, n := ids(&l, .Opaque)
	testing.expect_value(t, n, 4)
	testing.expect_value(t, got, [8]u32{4, 2, 1, 3, 0, 0, 0, 0})
	got, n = ids(&l, .Transparent)
	testing.expect_value(t, got, [8]u32{6, 7, 5, 0, 0, 0, 0, 0})

	build(&w, &l, .WebGPU) // no material key
	got, _ = ids(&l, .Opaque)
	testing.expect_value(t, got, [8]u32{4, 1, 3, 2, 0, 0, 0, 0})

	ortho_frame(&w, 0, 0) // sortObjects false: push order
	build(&w, &l, .WebGL)
	got, _ = ids(&l, .Opaque)
	testing.expect_value(t, got, [8]u32{1, 2, 3, 4, 0, 0, 0, 0})
}

@(test)
group_render_order_is_handed_down :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	put_geometry(w)
	put_material(w, 1, 1)
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO, layers = 1})
	put(w, 1, {kind = .Object, generation = 1, flags = AUTO | u32(abi.Node_Flag.Group), parent = 1, parent_generation = 1, layers = 1, render_order = -5})
	put(w, 2, mesh(1, 1, render_order = 3), {0, 0, -5})
	put(w, 3, mesh(2, 1, render_order = 0, parent = 2), {0, 0, -5}) // inside the Group: groupOrder -5 first
	commit(&w, 1)
	ortho_frame(&w, 0)
	l := make_lists(8)
	defer free_lists(l)
	build(&w, &l, .WebGL)
	got, _ := ids(&l, .Opaque)
	testing.expect_value(t, got, [8]u32{2, 1, 0, 0, 0, 0, 0, 0})
}

@(test)
layers_frustum_and_material_visibility_filter_items :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	put_geometry(w)
	put_material(w, 1, 1)
	scene.material_chunk(w.pools, 0).render.record[1] = {kind = .Basic, id = 2} // invisible material
	culled := AUTO | u32(abi.Node_Flag.Frustum_Culled)
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO, layers = 1})
	put(w, 1, mesh(1, 1, culled), {0, 0, -5}) // inside
	put(w, 2, mesh(2, 1, culled), {30, 0, -5}) // outside, culled
	put(w, 3, mesh(3, 1, AUTO), {30, 0, -5}) // outside, frustumCulled false: kept
	put(w, 4, mesh(4, 1, culled), {10.5, 0, -5}) // sphere overlaps the edge: kept
	put(w, 5, mesh(5, 1, layers = 2), {0, 0, -5}) // other layer
	put(w, 6, mesh(6, 2), {0, 0, -5}) // material.visible false
	commit(&w, 1)
	ortho_frame(&w, 0, 0)
	l := make_lists(8)
	defer free_lists(l)
	build(&w, &l, .WebGL)
	got, _ := ids(&l, .Opaque)
	testing.expect_value(t, got, [8]u32{1, 3, 4, 0, 0, 0, 0, 0})
}

@(test)
material_arrays_give_one_item_per_group :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	put_material(w, 1, 1)
	put_material(w, 2, 2, transparent = true)
	scene.material_chunk(w.pools, 0).render.record[2] = {kind = .Basic, id = 3} // invisible
	// Lists (handle = slot + 1): materials [1, 2, 3] at 1..3; groups at 4..6 (materialIndex 1, 0, 2).
	lists := scene.list_chunk(w.pools, 0)
	lists.render.entry[0] = {value = 1, next = 2}
	lists.render.entry[1] = {value = 2, next = 3}
	lists.render.entry[2] = {value = 3}
	lists.render.entry[3] = {start = 0, count = 6, value = 1, next = 5}
	lists.render.entry[4] = {start = 6, count = 6, value = 0, next = 6}
	lists.render.entry[5] = {start = 12, count = 6, value = 2}
	scene.geometry_chunk(w.pools, 0).render.record[0] = {draw_count = drawlist.INF, bounds = {0, 0, 0, 1}, groups = 3, group_list = 4}
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO, layers = 1})
	put(w, 1, mesh(1, 1, AUTO | u32(abi.Node_Flag.Material_Array)), {0, 0, -5})
	commit(&w, 1)
	ortho_frame(&w, 0)
	l := make_lists(8)
	defer free_lists(l)
	build(&w, &l, .WebGL)
	testing.expect_value(t, l.list.count, 2) // the invisible third material draws nothing
	testing.expect_value(t, l.list.counts[.Opaque], 1)
	testing.expect_value(t, l.list.counts[.Transparent], 1)
	opaque := l.list.items[l.list.order[.Opaque][0]]
	testing.expect_value(t, opaque.material, 1)
	testing.expect_value(t, opaque.group_start, 6)
	transparent := l.list.items[l.list.order[.Transparent][0]]
	testing.expect_value(t, transparent.material, 2)
	testing.expect_value(t, transparent.group_start, 0)
}
