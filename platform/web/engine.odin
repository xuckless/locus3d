// The engine's static memory regions on web, and which thread may touch each. This is the only engine-wide static.
// Pools grow in pages taken with memory.grow (never .bss: a zero-filled static is resident even when unused).
package web

import "../../core/abi"
import "../../core/frame"
import "../../core/render"
import "../../core/rhi"
import "../../core/scene"

Engine_State :: enum u32 {
	Uninitialised = 0, // .bss default
	Initialised   = 1,
}

// Ownership per field (see AGENTS.md "Multi-instance rules"):
//   pools         tables: the engine instance publishes chunk addresses/counts, main writes `wanted`. Chunk contents:
//                 live copies are main's (the query instance may read them), snapshots move with their commit buffer
//                 (main writes, the engine reads), render copies are the engine's.
//   channel       commit buffers move between main and the engine per js/src/runtime/frame-protocol.ts;
//                 the diagnostics words (frames, apply_ms, render_ms) are written by the engine thread only.
//   requests      geometry request ring: the engine thread writes entries and `head`, main reads them and writes `tail`.
//   graph, last_frame, scratch, device, renderer   engine thread only.
Engine :: struct {
	state:      Engine_State,
	init_count: u32,
	pools:      abi.Pools,
	channel:    abi.Channel,
	requests:   abi.Geometry_Requests,
	graph:      scene.Graph,
	last_frame: abi.Frame_Record,
	scratch:    frame.Scratch,
	device:     rhi.Device,
	renderer:   render.Renderer,
}

engine: Engine
