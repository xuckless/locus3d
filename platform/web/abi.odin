// Link-time addresses of the engine's static regions, read once by js/src/runtime/addresses.ts. Only the linker knows
// these; every offset, size, stride and enum value JS needs comes from the generated js/src/abi/abi.ts instead.
package web

// Instance regions
@(export) abi_query_stack_top :: proc "contextless" () -> uintptr { return uintptr(&query_stack) + size_of(query_stack) }
@(export) abi_query_tls_base :: proc "contextless" () -> rawptr { return &query_tls }
@(export) abi_query_out :: proc "contextless" () -> rawptr { return &query_out }

// Engine statics (layouts: abi.Pools, abi.Channel, abi.Geometry_Requests)
@(export) abi_engine_init_count :: proc "contextless" () -> rawptr { return &engine.init_count }
@(export) abi_pools :: proc "contextless" () -> rawptr { return &engine.pools }
@(export) abi_channel :: proc "contextless" () -> rawptr { return &engine.channel }
@(export) abi_requests :: proc "contextless" () -> rawptr { return &engine.requests }
