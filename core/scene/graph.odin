// Engine-private scene graph over the render copies of the object pool: child links derived from parent handles,
// world matrices, and the deferred world-matrix update run over dirty subtrees only.
//
// The update is three.js Object3D.updateMatrixWorld() restricted to "forced" nodes (matrixAutoUpdate, or an ancestor
// below the update root with it): there the result depends only on the node's inputs and its parent's world matrix,
// so re-running it on unchanged inputs changes nothing and clean subtrees can be skipped. Main computes every other node
// itself and sends its matrices (matrix entries); see js/src/core/world-matrix.ts.
package scene

import "../abi"
import "../transform"

Matrix4 :: transform.Matrix4

// Deeper chains are treated as broken (a cycle written by a buggy facade must not hang the engine).
MAX_DEPTH :: 256

// Child links of one slot, rebuilt from its node record when that record changes.
Link :: struct {
	parent:       Handle,
	first_child:  Handle,
	next_sibling: Handle,
	prev_sibling: Handle,
	// Generation the slot's children were linked under; a change detaches them (the slot died or was reused). Live
	// slots have generation >= 1 (main), so a never-used slot (0) also resets on first use.
	generation:   u32,
	// Queued in its chunk's world-dirty list.
	dirty:        bool,
}

// Engine-private companion of one object chunk (allocated with it, never moved).
Object_Extra :: struct {
	world:        [CHUNK_SLOTS]Matrix4,
	// Local matrices sent by main for Local_From_Main nodes.
	local:        [CHUNK_SLOTS]Matrix4,
	link:         [CHUNK_SLOTS]Link,
	dirty_count:  u32,
	// Slots whose world matrix (or subtree) may be stale; drained by update_world for their root.
	dirty:        [CHUNK_SLOTS]u32,
	relink_count: u32,
	// Slots whose node record changed in the commit being applied.
	relink:       [CHUNK_SLOTS]u32,
}

Graph :: struct {
	extras:      [MAX_POOL_CHUNKS]^Object_Extra,
	extra_count: u32,
}

// Allocates the companions of newly published object chunks. False if memory ran out.
attach_extras :: proc "contextless" (g: ^Graph, pools: ^abi.Pools, alloc: Chunk_Alloc) -> bool {
	for g.extra_count < chunk_count(pools, .Object) {
		p := (^Object_Extra)(alloc(size_of(Object_Extra)))
		if p == nil do return false
		g.extras[g.extra_count] = p
		g.extra_count += 1
	}
	return true
}

// Render-copy records and the companion of a handle, or nil outside the pool.
render_node :: proc "contextless" (pools: ^abi.Pools, h: Handle) -> ^abi.Object_Node {
	if h == 0 do return nil
	c, s := split(h)
	chunk := object_chunk(pools, c)
	return nil if chunk == nil else &chunk.render.node[s]
}

extra :: #force_inline proc "contextless" (g: ^Graph, h: Handle) -> (^Object_Extra, u32) {
	c, s := split(h)
	if c >= g.extra_count do return nil, 0
	return g.extras[c], s
}

world :: proc "contextless" (g: ^Graph, h: Handle) -> ^Matrix4 {
	ex, s := extra(g, h)
	return nil if ex == nil else &ex.world[s]
}

// The parent a node record names, if that slot is alive with the expected generation; else 0.
valid_parent :: proc "contextless" (pools: ^abi.Pools, h: Handle) -> Handle {
	n := render_node(pools, h)
	if n == nil || n.parent == 0 do return 0
	p := render_node(pools, Handle(n.parent))
	if p == nil || p.kind == .None || p.generation != n.parent_generation do return 0
	return Handle(n.parent)
}

mark_dirty :: proc "contextless" (g: ^Graph, h: Handle) {
	ex, s := extra(g, h)
	if ex == nil || ex.link[s].dirty do return
	ex.link[s].dirty = true
	ex.dirty[ex.dirty_count] = s
	ex.dirty_count += 1
}

// Called by apply for every node record it copied; links are rebuilt by relink once the whole buffer is applied.
note_node_changed :: proc "contextless" (g: ^Graph, h: Handle) {
	ex, s := extra(g, h)
	if ex == nil do return
	ex.relink[ex.relink_count] = s
	ex.relink_count += 1
}

// Rebuilds child links for every node noted since the last call. Two passes: first every slot whose generation changed
// drops its children (they named the old generation), then every noted node links under the parent its record names.
relink :: proc "contextless" (g: ^Graph, pools: ^abi.Pools) {
	for c in 0 ..< g.extra_count {
		ex := g.extras[c]
		for i in 0 ..< ex.relink_count {
			s := ex.relink[i]
			n := &object_chunk(pools, c).render.node[s]
			l := &ex.link[s]
			if l.generation == n.generation do continue
			l.generation = n.generation
			ex.world[s], ex.local[s] = transform.IDENTITY, transform.IDENTITY // three's defaults for a new object
			for child := l.first_child; child != 0; {
				cx, cs := extra(g, child)
				next := cx.link[cs].next_sibling
				cl := &cx.link[cs]
				cl.parent, cl.prev_sibling, cl.next_sibling = 0, 0, 0
				mark_dirty(g, child)
				child = next
			}
			l.first_child = 0
		}
	}
	for c in 0 ..< g.extra_count {
		ex := g.extras[c]
		for i in 0 ..< ex.relink_count {
			h := handle(c, ex.relink[i])
			link_under(g, h, valid_parent(pools, h))
			mark_dirty(g, h)
		}
		ex.relink_count = 0
	}
}

@(private)
link_under :: proc "contextless" (g: ^Graph, h: Handle, parent: Handle) {
	ex, s := extra(g, h)
	l := &ex.link[s]
	if l.parent == parent do return
	if l.parent != 0 {
		if l.prev_sibling != 0 {
			px, ps := extra(g, l.prev_sibling)
			px.link[ps].next_sibling = l.next_sibling
		} else {
			ox, os := extra(g, l.parent)
			ox.link[os].first_child = l.next_sibling
		}
		if l.next_sibling != 0 {
			nx, ns := extra(g, l.next_sibling)
			nx.link[ns].prev_sibling = l.prev_sibling
		}
	}
	l.parent, l.prev_sibling, l.next_sibling = parent, 0, 0
	if parent == 0 do return
	px, ps := extra(g, parent)
	first := px.link[ps].first_child
	l.next_sibling = first
	if first != 0 {
		fx, fs := extra(g, first)
		fx.link[fs].prev_sibling = h
	}
	px.link[ps].first_child = h
}

// Walks up the links of `h`: its root, whether every node on the way (itself included) is visible, and whether the
// chain is intact. Used by the draw list.
root_of :: proc "contextless" (g: ^Graph, pools: ^abi.Pools, h: Handle) -> (root: Handle, visible: bool, ok: bool) {
	visible = true
	cur := h
	for _ in 0 ..< MAX_DEPTH {
		n := render_node(pools, cur)
		if n == nil || n.kind == .None do return 0, false, false
		if n.flags & u32(Node_Flag.Visible) == 0 do visible = false
		ex, s := extra(g, cur)
		parent := ex.link[s].parent
		if parent == 0 do return cur, visible, true
		cur = parent
	}
	return 0, false, false
}

// The deferred world-matrix update of `root` (three's root.updateMatrixWorld()) for every dirty node under it. Dirty
// nodes in other trees stay queued until their own root is updated.
update_world :: proc "contextless" (g: ^Graph, pools: ^abi.Pools, root: Handle, root_generation: u32) {
	r := render_node(pools, root)
	if r == nil || r.kind == .None || r.generation != root_generation do return
	for c in 0 ..< g.extra_count {
		ex := g.extras[c]
		for i in 0 ..< ex.dirty_count {
			s := ex.dirty[i]
			if !ex.link[s].dirty do continue
			h := handle(c, s)
			// A dirty ancestor under root processes this subtree itself (before or after this entry).
			under, forced_in, ancestor_dirty := placement(g, pools, h, root)
			if !under || ancestor_dirty do continue
			parent := ex.link[s].parent
			process(g, pools, h, forced_in, world(g, parent) if parent != 0 else nil)
		}
	}
	// Drop entries processed in this pass (their dirty flag is clear); the rest belong to other roots.
	for c in 0 ..< g.extra_count {
		ex := g.extras[c]
		kept: u32 = 0
		for i in 0 ..< ex.dirty_count {
			s := ex.dirty[i]
			if !ex.link[s].dirty do continue
			ex.dirty[kept] = s
			kept += 1
		}
		ex.dirty_count = kept
	}
}

// Where `h` sits relative to `root`: inside its subtree, whether a node strictly between root (inclusive) and `h`
// forces recomputation (has Auto), and whether an ancestor below or at root is itself queued dirty.
@(private)
placement :: proc "contextless" (g: ^Graph, pools: ^abi.Pools, h: Handle, root: Handle) -> (under: bool, forced_in: bool, ancestor_dirty: bool) {
	if h == root do return true, false, false
	ex, s := extra(g, h)
	cur := ex.link[s].parent
	for _ in 0 ..< MAX_DEPTH {
		if cur == 0 do return false, false, false
		n := render_node(pools, cur)
		cx, cs := extra(g, cur)
		if n.flags & u32(Node_Flag.Auto) != 0 do forced_in = true
		if cx.link[cs].dirty do ancestor_dirty = true
		if cur == root do return true, forced_in, ancestor_dirty
		cur = cx.link[cs].parent
	}
	return false, false, false
}

// One node of updateMatrixWorld (forced branch only) and its subtree. Non-forced nodes keep the matrices main sent.
@(private)
process :: proc "contextless" (g: ^Graph, pools: ^abi.Pools, h: Handle, forced_in: bool, parent_world: ^Matrix4) {
	c, s := split(h)
	chunk := object_chunk(pools, c)
	ex := g.extras[c]
	n := &chunk.render.node[s]
	forced := forced_in || n.flags & u32(Node_Flag.Auto) != 0
	if forced && n.flags & u32(Node_Flag.World_Auto) != 0 {
		local: Matrix4
		if n.flags & u32(Node_Flag.Local_From_Main) != 0 {
			local = ex.local[s]
		} else {
			local = transform.compose(chunk.render.position[s].value, chunk.render.quaternion[s].value, chunk.render.scale[s].value)
		}
		ex.world[s] = transform.multiply(parent_world, &local) if parent_world != nil else local
	}
	ex.link[s].dirty = false
	for child := ex.link[s].first_child; child != 0; {
		cx, cs := extra(g, child)
		next := cx.link[cs].next_sibling
		process(g, pools, child, forced, &ex.world[s])
		child = next
	}
}
