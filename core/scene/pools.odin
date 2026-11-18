// Pools of fixed-size chunks at addresses that never move (S5): handles, chunk lookup, and growth by the engine instance.
// Layouts come from core/abi (generated from tools/layout/schema.ts). Main allocates slots inside published chunks;
// only the engine instance allocates chunks (AGENTS.md "Multi-instance rules").
package scene

import "base:intrinsics"
import "../abi"

Real :: abi.Real
Object_Kind :: abi.Object_Kind
Node_Flag :: abi.Node_Flag
Pool_Kind :: abi.Pool_Kind
CHUNK_SLOTS :: abi.CHUNK_SLOTS
MAX_POOL_CHUNKS :: abi.MAX_POOL_CHUNKS
CHUNK_SHIFT :: 12
#assert(1 << CHUNK_SHIFT == CHUNK_SLOTS)

// Global slot + 1 within one pool; 0 means "none". Facades and links hold handles, never pointers.
Handle :: distinct u32

// Returns zeroed memory aligned to 64 bytes that is never freed (the platform decides where it comes from), or nil.
Chunk_Alloc :: #type proc "contextless" (size: uint) -> rawptr

// Bytes of one chunk of each pool.
CHUNK_BYTES :: [Pool_Kind]uint {
	.Object        = size_of(abi.Object_Chunk),
	.Material      = size_of(abi.Material_Chunk),
	.Geometry      = size_of(abi.Geometry_Chunk),
	.Matrix_List_0 = size_of(abi.Matrix_List_Chunk),
	.Matrix_List_1 = size_of(abi.Matrix_List_Chunk),
	.Attribute     = size_of(abi.Attribute_Chunk),
	.Staging_0     = size_of(abi.Staging_Chunk),
	.Staging_1     = size_of(abi.Staging_Chunk),
	.Upload_List_0 = size_of(abi.Upload_List_Chunk),
	.Upload_List_1 = size_of(abi.Upload_List_Chunk),
	.List          = size_of(abi.List_Chunk),
}

split :: #force_inline proc "contextless" (h: Handle) -> (chunk: u32, slot: u32) {
	g := u32(h) - 1
	return g >> CHUNK_SHIFT, g & (CHUNK_SLOTS - 1)
}

handle :: #force_inline proc "contextless" (chunk, slot: u32) -> Handle {
	return Handle((chunk << CHUNK_SHIFT | slot) + 1)
}

// Chunks of `kind` whose address is published (acquire: the address and zeroed memory are visible).
chunk_count :: proc "contextless" (pools: ^abi.Pools, kind: Pool_Kind) -> u32 {
	return min(intrinsics.atomic_load(&pools.tables[kind].chunk_count), MAX_POOL_CHUNKS)
}

chunk_address :: #force_inline proc "contextless" (pools: ^abi.Pools, kind: Pool_Kind, c: u32) -> rawptr {
	return rawptr(uintptr(pools.tables[kind].chunks[c]))
}

object_chunk :: proc "contextless" (pools: ^abi.Pools, c: u32) -> ^abi.Object_Chunk {
	if c >= chunk_count(pools, .Object) do return nil
	return (^abi.Object_Chunk)(chunk_address(pools, .Object, c))
}

material_chunk :: proc "contextless" (pools: ^abi.Pools, c: u32) -> ^abi.Material_Chunk {
	if c >= chunk_count(pools, .Material) do return nil
	return (^abi.Material_Chunk)(chunk_address(pools, .Material, c))
}

geometry_chunk :: proc "contextless" (pools: ^abi.Pools, c: u32) -> ^abi.Geometry_Chunk {
	if c >= chunk_count(pools, .Geometry) do return nil
	return (^abi.Geometry_Chunk)(chunk_address(pools, .Geometry, c))
}

attribute_chunk :: proc "contextless" (pools: ^abi.Pools, c: u32) -> ^abi.Attribute_Chunk {
	if c >= chunk_count(pools, .Attribute) do return nil
	return (^abi.Attribute_Chunk)(chunk_address(pools, .Attribute, c))
}

list_chunk :: proc "contextless" (pools: ^abi.Pools, c: u32) -> ^abi.List_Chunk {
	if c >= chunk_count(pools, .List) do return nil
	return (^abi.List_Chunk)(chunk_address(pools, .List, c))
}

// Engine instance only: allocates chunks of every pool up to what main asked for (at least `minimum`), publishing each
// address before the count (release). Returns false if an allocation failed (memory exhausted); the pool then stays at
// its current size.
grow :: proc "contextless" (pools: ^abi.Pools, alloc: Chunk_Alloc, minimum: [Pool_Kind]u32) -> bool {
	sizes := CHUNK_BYTES
	ok := true
	for kind in Pool_Kind {
		t := &pools.tables[kind]
		wanted := min(max(intrinsics.atomic_load(&t.wanted), minimum[kind]), MAX_POOL_CHUNKS)
		for c := intrinsics.atomic_load(&t.chunk_count); c < wanted; c += 1 {
			p := alloc(sizes[kind])
			if p == nil {
				ok = false
				break
			}
			intrinsics.atomic_store(&t.chunks[c], u32(uintptr(p)))
			intrinsics.atomic_store(&t.chunk_count, c + 1)
		}
	}
	return ok
}
