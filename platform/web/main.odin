// WASM entry points for the js_wasm32 target: the only place that decides which engine procs are exported to JS.
package web

import "base:intrinsics"
import "base:runtime"
import "../../core/abi"
import "../../core/frame"
import "../../core/render"
import "../../core/rhi"
import "../../core/scene"
import "../../core/transform"
import "../../core/version"

// The canvas the host's surface lookup resolves; the host maps any selector to the engine's one canvas.
CANVAS_SELECTOR :: "#locus3d-canvas"

WASM_PAGE :: 64 * 1024

// Chunks every pool starts with, so main can bind its first objects without waiting for the engine.
MINIMUM_CHUNKS :: [abi.Pool_Kind]u32 {
	.Object        = 1,
	.Material      = 1,
	.Geometry      = 1,
	.Matrix_List_0 = 1,
	.Matrix_List_1 = 1,
	.Attribute     = 1,
	.Staging_0     = 1,
	.Staging_1     = 1,
	.Upload_List_0 = 1,
	.Upload_List_1 = 1,
	.List          = 1,
}

// Pool chunks are whole fresh pages from memory.grow: zeroed, page-aligned, never freed, and not resident until touched.
// A memory created at its maximum (main-single without resizable buffers, see js/src/runtime/memory.ts) cannot grow;
// chunks then come from the heap, zeroed.
chunk_alloc :: proc "contextless" (size: uint) -> rawptr {
	pages := (size + WASM_PAGE - 1) / WASM_PAGE
	previous := intrinsics.wasm_memory_grow(0, uintptr(pages))
	if previous >= 0 do return rawptr(uintptr(previous) * WASM_PAGE)
	context = runtime.default_context()
	p, err := runtime.mem_alloc(int(size), 64)
	return nil if err != nil else raw_data(p)
}

// Returns the engine version packed as major*10000 + minor*100 + patch.
@(export, link_name = "locus_version")
locus_version :: proc "contextless" () -> u32 {
	return version.packed()
}

// Engine instance: starts acquiring the GPU device; progress is reported through locus_host.gpu_phase_changed.
@(export)
gpu_start :: proc "contextless" () {
	context = runtime.default_context()
	rhi.start(&engine.device, CANVAS_SELECTOR, RHI_HOST)
}

// Engine instance: grows every pool toward what main asked for (Pool_Table.wanted). False if memory ran out.
@(export)
pools_grow :: proc "contextless" () -> bool {
	grown := scene.grow(&engine.pools, chunk_alloc, MINIMUM_CHUNKS)
	attached := scene.attach_extras(&engine.graph, &engine.pools, chunk_alloc)
	if !grown || !attached do report_error("pools_grow: engine memory exhausted")
	return grown && attached
}

// Engine instance: applies commit buffer `index` (which the caller owns per the frame protocol) to the render copies.
// Returns the commit id it contained.
@(export)
frame_apply :: proc "contextless" (index: u32) -> u32 {
	if index >= frame.BUFFER_COUNT {
		report_error("frame_apply: buffer index out of range")
		return 0
	}
	id := frame.apply(&engine.channel, index, &engine.pools, &engine.graph, &engine.last_frame, &engine.scratch)
	context = runtime.default_context()
	render.apply_uploads(&engine.renderer, &engine.device, &engine.pools, &engine.channel.buffers[index], index, context.allocator)
	return id
}

// Engine instance: renders the render copies and publishes renderer.info.render of the frame in the channel.
// Returns false when nothing was presented (device not ready, zero size).
@(export)
frame_render :: proc "contextless" () -> bool {
	context = runtime.default_context()
	drawn := render.render_frame(&engine.renderer, &engine.device, &engine.pools, &engine.graph, &engine.last_frame, &engine.requests, context.allocator)
	stats := engine.renderer.stats
	engine.channel.render_triangles = stats.triangles
	intrinsics.atomic_store(&engine.channel.render_calls, stats.calls)
	return drawn
}

// Query instance (read-only): world position of object `h` composed from main's live transforms up the parent chain
// (as if every node had matrixAutoUpdate), into query_out[0..3]. False for a broken chain.
@(export)
query_world_position :: proc "contextless" (h: u32) -> bool {
	m := transform.IDENTITY
	cur := scene.Handle(h)
	for _ in 0 ..< scene.MAX_DEPTH {
		c, s := scene.split(cur)
		chunk := scene.object_chunk(&engine.pools, c)
		if cur == 0 || chunk == nil do return false
		live := &chunk.live
		local := transform.compose(live.position[s].value, live.quaternion[s].value, live.scale[s].value)
		m = transform.multiply(&local, &m)
		n := &live.node[s]
		if n.parent == 0 {
			query_out.values = {}
			query_out.values[0], query_out.values[1], query_out.values[2] = m[12], m[13], m[14]
			return true
		}
		cur = scene.Handle(n.parent)
	}
	return false
}

// Test probe (read-only, either instance): the engine's world matrix of object `h` into query_out. Engine-private
// state, so only meaningful while the engine thread is idle (after main awaited `presented`). False for a dead slot.
@(export)
probe_engine_world :: proc "contextless" (h: u32) -> bool {
	n := scene.render_node(&engine.pools, scene.Handle(h))
	w := scene.world(&engine.graph, scene.Handle(h))
	if n == nil || n.kind == .None || w == nil do return false
	query_out.values = w^
	return true
}

// Test probe: 1 if objects [first, first+count) all have the same position in `source`, else 0. Read-only.
@(export)
probe_positions_uniform :: proc "contextless" (source: abi.Probe_Source, first: u32, count: u32) -> u32 {
	if count == 0 || first == 0 do return 0
	p0: [3]abi.Real
	for i in 0 ..< count {
		c, s := scene.split(scene.Handle(first + i))
		chunk := scene.object_chunk(&engine.pools, c)
		if chunk == nil do return 0
		p := chunk.render.position[s].value if source == .Render else chunk.live.position[s].value
		if i == 0 do p0 = p
		if p != p0 do return 0
	}
	return 1
}

// Test probe: GPU buffers the renderer holds for attributes. Engine-private state, so only meaningful while the
// engine thread is idle (after main awaited `presented`).
@(export)
probe_gpu_buffers :: proc "contextless" () -> u32 {
	return render.live_buffers(&engine.renderer)
}
