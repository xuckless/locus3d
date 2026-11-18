// Unit tests for the engine core on the native target: pools, commit apply, graph links, deferred world update,
// and Matrix4 (render lists: drawlist_test.odin). Chunks come from MAP_32BIT pages so their addresses fit the ABI's u32 chunk table.
package engine_test

import "core:sys/linux"
import "core:testing"
import "../../../core/abi"
import "../../../core/frame"
import "../../../core/scene"
import "../../../core/transform"

alloc32 :: proc "contextless" (size: uint) -> rawptr {
	p, err := linux.mmap(0, size, {.READ, .WRITE}, {.PRIVATE, .ANONYMOUS, .X86_32BIT})
	return nil if err != nil else p
}

World :: struct {
	pools:   ^abi.Pools,
	graph:   ^scene.Graph,
	channel: ^abi.Channel,
	scratch: ^frame.Scratch,
	frame:   abi.Frame_Record,
}

make_world :: proc(t: ^testing.T) -> World {
	w := World{pools = new(abi.Pools), graph = new(scene.Graph), channel = new(abi.Channel), scratch = new(frame.Scratch)}
	for &table in w.pools.tables do table.wanted = 1
	testing.expect(t, scene.grow(w.pools, alloc32, {}))
	testing.expect(t, scene.attach_extras(w.graph, w.pools, alloc32))
	return w
}

destroy_world :: proc(w: World) {
	free(w.pools)
	free(w.graph)
	free(w.channel)
	free(w.scratch)
}

AUTO :: u32(abi.Node_Flag.Visible) | u32(abi.Node_Flag.Auto) | u32(abi.Node_Flag.World_Auto)

// What main does for one object: writes snapshot 0 and sets the dirty bits of every group.
put :: proc(w: World, slot: u32, node: abi.Object_Node, position: [3]abi.Real = {}) {
	chunk := scene.object_chunk(w.pools, 0)
	chunk.snap[0].node[slot] = node
	chunk.snap[0].position[slot].value = position
	chunk.snap[0].quaternion[slot].value = {0, 0, 0, 1}
	chunk.snap[0].scale[slot].value = {1, 1, 1}
	bits := &chunk.dirty[0]
	for g in ([]^abi.Group_Bits{&bits.position, &bits.quaternion, &bits.scale, &bits.node}) do g.words[slot / 32] |= 1 << (slot % 32)
}

move :: proc(w: World, slot: u32, position: [3]abi.Real) {
	chunk := scene.object_chunk(w.pools, 0)
	chunk.snap[0].position[slot].value = position
	chunk.dirty[0].position.words[slot / 32] |= 1 << (slot % 32)
}

commit :: proc(w: ^World, roots: ..scene.Handle) {
	buf := &w.channel.buffers[0]
	for r, i in roots {
		buf.update_roots[i] = u32(r)
		buf.update_generations[i] = 1
	}
	buf.update_count = u32(len(roots))
	frame.apply(w.channel, 0, w.pools, w.graph, &w.frame, w.scratch)
}

translation :: proc(x, y, z: abi.Real) -> transform.Matrix4 {
	m := transform.IDENTITY
	m[12], m[13], m[14] = x, y, z
	return m
}

@(test)
world_matrices_follow_parents_and_only_dirty_subtrees_recompute :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO})
	put(w, 1, {kind = .Object, generation = 1, flags = AUTO, parent = 1, parent_generation = 1}, {1, 0, 0})
	put(w, 2, {kind = .Mesh, generation = 1, flags = AUTO, parent = 2, parent_generation = 1}, {0, 2, 0})
	put(w, 3, {kind = .Scene, generation = 1, flags = AUTO}) // another root
	put(w, 4, {kind = .Object, generation = 1, flags = AUTO, parent = 4, parent_generation = 1}, {5, 0, 0})
	commit(&w, 1)
	testing.expect_value(t, scene.world(w.graph, 3)^, translation(1, 2, 0))
	testing.expect_value(t, scene.world(w.graph, 5)^, transform.IDENTITY) // other root: not updated yet

	move(w, 1, {10, 0, 0})
	commit(&w, 1)
	testing.expect_value(t, scene.world(w.graph, 3)^, translation(10, 2, 0))
	commit(&w, 4)
	testing.expect_value(t, scene.world(w.graph, 5)^, translation(5, 0, 0))
}

@(test)
non_forced_nodes_keep_main_matrices_and_local_from_main_is_used :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	manual := u32(abi.Node_Flag.Visible) | u32(abi.Node_Flag.World_Auto) | u32(abi.Node_Flag.Local_From_Main)
	put(w, 0, {kind = .Scene, generation = 1, flags = manual})
	put(w, 1, {kind = .Object, generation = 1, flags = manual, parent = 1, parent_generation = 1}, {1, 0, 0})
	put(w, 2, {kind = .Object, generation = 1, flags = AUTO, parent = 2, parent_generation = 1}, {0, 1, 0})
	lists := (^abi.Matrix_List_Chunk)(scene.chunk_address(w.pools, .Matrix_List_0, 0))
	lists.entries[0] = {slot = 1, generation = 1, role = .World, value = translation(7, 0, 0)}
	w.channel.buffers[0].matrix_count = 1
	commit(&w, 1)
	testing.expect_value(t, scene.world(w.graph, 2)^, translation(7, 0, 0)) // non-forced: what main sent
	testing.expect_value(t, scene.world(w.graph, 3)^, translation(7, 1, 0)) // forced child of it

	// Flip the scene to auto: the manual child is now forced and uses its local matrix from main.
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO})
	lists.entries[0] = {slot = 1, generation = 1, role = .Local, value = translation(0, 0, 3)}
	w.channel.buffers[0].matrix_count = 1
	commit(&w, 1)
	testing.expect_value(t, scene.world(w.graph, 2)^, translation(0, 0, 3))
	testing.expect_value(t, scene.world(w.graph, 3)^, translation(0, 1, 3))
}

@(test)
a_reused_slot_detaches_children_of_the_old_generation :: proc(t: ^testing.T) {
	w := make_world(t)
	defer destroy_world(w)
	put(w, 0, {kind = .Scene, generation = 1, flags = AUTO})
	put(w, 1, {kind = .Object, generation = 1, flags = AUTO, parent = 1, parent_generation = 1}, {1, 0, 0})
	put(w, 2, {kind = .Object, generation = 1, flags = AUTO, parent = 2, parent_generation = 1})
	commit(&w, 1)
	r, _, ok := scene.root_of(w.graph, w.pools, 3)
	testing.expect(t, ok && r == 1)
	put(w, 1, {kind = .Object, generation = 2, flags = AUTO, parent = 1, parent_generation = 1}) // released and reused
	commit(&w, 1)
	r, _, ok = scene.root_of(w.graph, w.pools, 3)
	testing.expect(t, ok && r == 3)
	testing.expect_value(t, scene.world(w.graph, 2)^, transform.IDENTITY)
}

@(test)
matrix4_matches_three :: proc(t: ^testing.T) {
	// three: new Matrix4().compose(new Vector3(1,2,3), new Quaternion(0.1,0.2,0.3,0.9273618495495703), new Vector3(2,3,4))
	m := transform.compose({1, 2, 3}, {0.1, 0.2, 0.3, 0.9273618495495703}, {2, 3, 4})
	testing.expect_value(t, m[0], (1 - (0.2 * 0.4 + 0.3 * 0.6)) * 2)
	testing.expect_value(t, m[12], 1)
	testing.expect_value(t, transform.invert(transform.IDENTITY), transform.IDENTITY)
	testing.expect_value(t, transform.invert({}), transform.Matrix4{})
	a := translation(1, 2, 3)
	b := translation(4, 5, 6)
	testing.expect_value(t, transform.multiply(&a, &b), translation(5, 7, 9))
}
