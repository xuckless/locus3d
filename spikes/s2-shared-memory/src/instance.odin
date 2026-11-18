// Per-instance runtime regions and the once-only engine init: what lets two instances share one memory.
package spike

import "base:intrinsics"
import "base:runtime"

QUERY_STACK_SIZE :: 256 * 1024
QUERY_TLS_CAPACITY :: 4096

// Static regions owned by the main-thread (query) instance. The worker instance keeps the
// linker's stack ([0, 1 MiB) with --stack-first) and the TLS block __wasm_init_memory set up.
Query_Stack :: struct #align (16) {
	bytes: [QUERY_STACK_SIZE]u8,
}
Query_Tls :: struct #align (16) {
	bytes: [QUERY_TLS_CAPACITY]u8,
}
query_stack: Query_Stack
query_tls: Query_Tls
query_hit: Ray_Hit // main instance's out-param slot for query_raycast

// Engine lifecycle, written only by engine_init. Detects a second init (e.g. a re-run of data init).
Engine_State :: enum u32 {
	Uninitialised = 0, // .bss default
	Initialised   = 1,
}
engine_state: Engine_State
engine_init_count: u32

// .data word with a non-zero initial value; the worker overwrites it so a second
// __wasm_init_memory (which would restore 1234) becomes visible.
data_sentinel: u32 = 1234
DATA_SENTINEL_WORKER :: 5678

// Odin (dev-2026-11) emits package-level @(thread_local) globals as plain globals on wasm targets
// (verified in the LLVM IR), so this one is shared by every instance. Kept to prove that hazard.
@(thread_local)
package_tls_sentinel: u32

// A proc-local @(thread_local) static is real wasm TLS (lives in the per-instance block at __tls_base).
tls_sentinel_ptr :: proc "contextless" () -> ^u32 {
	@(thread_local) sentinel: u32
	return &sentinel
}

// Called exactly once, by the worker instance, before the main instance is created.
@(export)
engine_init :: proc "contextless" () {
	intrinsics.atomic_add(&engine_init_count, 1)
	if engine_state == .Initialised do return
	context = runtime.default_context()
	runtime.wasm_allocator_init(&runtime.global_default_wasm_allocator_data) // eager: lazy init is racy
	data_sentinel = DATA_SENTINEL_WORKER
	intrinsics.atomic_store(&engine_state, Engine_State.Initialised)
}

@(export) tls_sentinel_addr :: proc "contextless" () -> rawptr { return tls_sentinel_ptr() }
@(export) tls_sentinel_bump :: proc "contextless" () -> u32 { p := tls_sentinel_ptr(); p^ += 1; return p^ }
@(export) package_tls_sentinel_addr :: proc "contextless" () -> rawptr { return &package_tls_sentinel }
@(export) package_tls_sentinel_bump :: proc "contextless" () -> u32 { package_tls_sentinel += 1; return package_tls_sentinel }

// ABI values: every export named abi_* is collected by web/abi.js into one object, so JS never
// hand-writes an address or offset.
@(export) abi_query_stack_top :: proc "contextless" () -> uintptr { return uintptr(&query_stack) + QUERY_STACK_SIZE }
@(export) abi_query_tls_base :: proc "contextless" () -> rawptr { return &query_tls }
@(export) abi_query_tls_capacity :: proc "contextless" () -> u32 { return QUERY_TLS_CAPACITY }
@(export) abi_query_hit :: proc "contextless" () -> rawptr { return &query_hit }
@(export) abi_hit_index :: proc "contextless" () -> uintptr { return offset_of(Ray_Hit, index) }
@(export) abi_hit_t :: proc "contextless" () -> uintptr { return offset_of(Ray_Hit, t) }
@(export) abi_hit_gen :: proc "contextless" () -> uintptr { return offset_of(Ray_Hit, gen) }
@(export) abi_hit_retries :: proc "contextless" () -> uintptr { return offset_of(Ray_Hit, retries) }
@(export) abi_engine_state :: proc "contextless" () -> rawptr { return &engine_state }
@(export) abi_engine_initialised :: proc "contextless" () -> u32 { return u32(Engine_State.Initialised) }
@(export) abi_engine_init_count :: proc "contextless" () -> rawptr { return &engine_init_count }
@(export) abi_data_sentinel :: proc "contextless" () -> rawptr { return &data_sentinel }
@(export) abi_data_sentinel_worker :: proc "contextless" () -> u32 { return DATA_SENTINEL_WORKER }
@(export) abi_control :: proc "contextless" () -> rawptr { return &scene.control }
@(export) abi_control_paused :: proc "contextless" () -> u32 { return u32(Control.Paused) }
@(export) abi_control_running :: proc "contextless" () -> u32 { return u32(Control.Running) }
@(export) abi_control_stop :: proc "contextless" () -> u32 { return u32(Control.Stop) }
@(export) abi_latest :: proc "contextless" () -> rawptr { return &scene.latest }
@(export) abi_world_buffers :: proc "contextless" () -> rawptr { return &scene.buffers }
@(export) abi_world_buffer_stride :: proc "contextless" () -> uintptr { return size_of(World_Buffer) }
@(export) abi_world_buffer_world :: proc "contextless" () -> uintptr { return offset_of(World_Buffer, world) }
@(export) abi_world_buffer_radius :: proc "contextless" () -> uintptr { return offset_of(World_Buffer, radius) }
@(export) abi_object_count :: proc "contextless" () -> u32 { return OBJECT_COUNT }
@(export) abi_base_radius :: proc "contextless" () -> f32 { return BASE_RADIUS }
@(export) abi_read_seqlock :: proc "contextless" () -> u32 { return u32(Read_Mode.Seqlock) }
@(export) abi_read_unsynchronized :: proc "contextless" () -> u32 { return u32(Read_Mode.Unsynchronized) }
@(export) abi_s2_in :: proc "contextless" () -> rawptr { return &s2_in }
@(export) abi_s2_out :: proc "contextless" () -> rawptr { return &s2_out }
@(export) abi_s2_capacity :: proc "contextless" () -> u32 { return S2_CAPACITY }
@(export) abi_alloc_control :: proc "contextless" () -> rawptr { return &alloc_control }
@(export) abi_alloc_worker_rounds :: proc "contextless" () -> rawptr { return &alloc_worker_rounds }
