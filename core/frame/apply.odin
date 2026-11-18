// Applying one commit buffer to the engine's render copies: dirty group runs per chunk (by bitmap), matrix entries,
// link rebuilds, then the buffer's deferred world-matrix updates. The protocol (buffer states and who may move them) is
// specified in js/src/runtime/frame-protocol.ts; this side only reads a buffer the protocol handed it (state Reading)
// and never touches the state words. Layouts come from core/abi.
package frame

import "base:intrinsics"
import "../abi"
import "../scene"

BUFFER_COUNT :: abi.COMMIT_BUFFER_COUNT

// Scratch for one group's dirty slots (engine thread only).
Scratch :: struct {
	slots: [abi.CHUNK_SLOTS]u32,
}

// Applies buffer `b` and empties it; returns the commit id it carried. Copies the frame record into `frame`.
apply :: proc "contextless" (ch: ^abi.Channel, b: u32, pools: ^abi.Pools, g: ^scene.Graph, frame: ^abi.Frame_Record, scratch: ^Scratch) -> u32 {
	buf := &ch.buffers[b]
	for c in 0 ..< scene.chunk_count(pools, .Object) {
		chunk := scene.object_chunk(pools, c)
		snap := &chunk.snap[b]
		bits := &chunk.dirty[b]
		groups := [4]struct {
			bits:     ^abi.Group_Bits,
			dst, src: rawptr,
			stride:   u32,
			node:     bool,
		} {
			{&bits.position, &chunk.render.position, &snap.position, size_of(abi.Object_Position), false},
			{&bits.quaternion, &chunk.render.quaternion, &snap.quaternion, size_of(abi.Object_Quaternion), false},
			{&bits.scale, &chunk.render.scale, &snap.scale, size_of(abi.Object_Scale), false},
			{&bits.node, &chunk.render.node, &snap.node, size_of(abi.Object_Node), true},
		}
		for grp in groups {
			n := drain(grp.bits, ([^]u8)(grp.dst), ([^]u8)(grp.src), grp.stride, scratch.slots[:])
			for i in 0 ..< n {
				h := scene.handle(c, scratch.slots[i])
				if grp.node do scene.note_node_changed(g, h)
				scene.mark_dirty(g, h)
			}
		}
	}
	for c in 0 ..< scene.chunk_count(pools, .Material) {
		chunk := scene.material_chunk(pools, c)
		drain(&chunk.dirty[b].record, ([^]u8)(&chunk.render.record), ([^]u8)(&chunk.snap[b].record), size_of(abi.Material_Record), scratch.slots[:])
	}
	for c in 0 ..< scene.chunk_count(pools, .Geometry) {
		chunk := scene.geometry_chunk(pools, c)
		drain(&chunk.dirty[b].record, ([^]u8)(&chunk.render.record), ([^]u8)(&chunk.snap[b].record), size_of(abi.Geometry_Record), scratch.slots[:])
	}
	for c in 0 ..< scene.chunk_count(pools, .Attribute) {
		chunk := scene.attribute_chunk(pools, c)
		drain(&chunk.dirty[b].record, ([^]u8)(&chunk.render.record), ([^]u8)(&chunk.snap[b].record), size_of(abi.Attribute_Record), scratch.slots[:])
	}
	for c in 0 ..< scene.chunk_count(pools, .List) {
		chunk := scene.list_chunk(pools, c)
		drain(&chunk.dirty[b].entry, ([^]u8)(&chunk.render.entry), ([^]u8)(&chunk.snap[b].entry), size_of(abi.List_Entry), scratch.slots[:])
	}
	scene.relink(g, pools) // before matrices: a reused slot starts from identity, then takes what main sent
	apply_matrices(buf, b, pools, g)
	for i in 0 ..< min(buf.update_count, abi.MAX_UPDATE_ROOTS) {
		scene.update_world(g, pools, scene.Handle(buf.update_roots[i]), buf.update_generations[i])
	}
	frame^ = buf.frame
	buf.update_count = 0
	buf.matrix_count = 0
	return buf.commit
}

// Matrix entries in order (a later entry for the same matrix wins); entries for dead slots are skipped.
@(private)
apply_matrices :: proc "contextless" (buf: ^abi.Commit_Buffer, b: u32, pools: ^abi.Pools, g: ^scene.Graph) {
	kind := abi.Pool_Kind(u32(abi.Pool_Kind.Matrix_List_0) + b)
	available := scene.chunk_count(pools, kind) * abi.MATRIX_LIST_CHUNK
	for i in 0 ..< min(buf.matrix_count, available) {
		list := (^abi.Matrix_List_Chunk)(scene.chunk_address(pools, kind, i / abi.MATRIX_LIST_CHUNK))
		e := &list.entries[i % abi.MATRIX_LIST_CHUNK]
		h := scene.Handle(e.slot + 1)
		n := scene.render_node(pools, h)
		if n == nil || n.kind == .None || n.generation != e.generation do continue
		ex, s := scene.extra(g, h)
		switch e.role {
		case .Local: ex.local[s] = e.value
		case .World: ex.world[s] = e.value
		}
		scene.mark_dirty(g, h)
	}
}

// Copies every dirty slot of one group from `src` to `dst` (adjacent slots in one copy), clears the bits, and lists the
// slots in `out`. Returns how many.
drain :: proc "contextless" (bits: ^abi.Group_Bits, dst, src: [^]u8, stride: u32, out: []u32) -> (n: u32) {
	for w in 0 ..< u32(abi.CHUNK_WORDS) {
		word := bits.words[w]
		if word == 0 do continue
		bits.words[w] = 0
		for word != 0 {
			lo := intrinsics.count_trailing_zeros(word)
			run := intrinsics.count_trailing_zeros(~(word >> lo))
			first := w * 32 + lo
			intrinsics.mem_copy_non_overlapping(&dst[first * stride], &src[first * stride], run * stride)
			for k in 0 ..< run {
				out[n] = first + k
				n += 1
			}
			word &~= u32((u64(1) << run) - 1) << lo
		}
	}
	return n
}
