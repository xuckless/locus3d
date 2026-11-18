// Per-instance runtime regions and the once-only engine init: what lets a read-only query instance share the engine's memory.
package web

import "base:intrinsics"
import "base:runtime"
import "vendor:wgpu"
import "../../core/abi"

// Static regions owned by the main-thread query instance. The engine instance keeps the linker's stack
// ([0, 1 MiB) with --stack-first) and the TLS block __wasm_init_memory set up.
Query_Stack :: struct #align (16) {
	bytes: [abi.QUERY_STACK_SIZE]u8,
}
Query_Tls :: struct #align (16) {
	bytes: [abi.QUERY_TLS_CAPACITY]u8,
}
query_stack: Query_Stack
query_tls: Query_Tls
query_out: abi.Query_Out // the query instance's only writable engine slot: results of query_* calls

// One-time engine init. Runs exactly once, in the engine instance (worker, or main in main-single mode),
// before any query instance exists. A second call is counted and ignored.
@(export)
engine_init :: proc "contextless" () {
	intrinsics.atomic_add(&engine.init_count, 1)
	if engine.state == .Initialised do return
	context = runtime.default_context()
	runtime.wasm_allocator_init(&runtime.global_default_wasm_allocator_data) // eager: lazy init is racy
	wgpu.g_context = context // its @(init) never runs under -no-entry-point
	pools_grow() // the minimum chunks, so main can bind its first objects without waiting
	intrinsics.atomic_store(&engine.state, Engine_State.Initialised)
}
