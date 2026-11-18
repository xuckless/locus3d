// Probes for allocator safety across instances (S3) and memory growth (S5).
package spike

import "base:intrinsics"
import "base:runtime"

ALLOC_LIVE :: 32

// Worker allocation loop state, written by main.
Alloc_Control :: enum u32 {
	Running = 0,
	Stop    = 1,
}
alloc_control: Alloc_Control
alloc_worker_rounds: u32

// Allocates/frees `rounds` blocks through the default (shared, emmalloc-based) heap, filling and
// verifying a per-call pattern. Returns how many blocks came back corrupted.
@(export)
alloc_stress :: proc "contextless" (rounds: u32, seed: u32) -> u32 {
	context = runtime.default_context()
	live: [ALLOC_LIVE][]u8
	errors: u32 = 0
	rng := seed | 1
	for round in 0 ..< rounds {
		slot := int(round % ALLOC_LIVE)
		if live[slot] != nil {
			tag := u8(seed + u32(slot))
			for b in live[slot] do if b != tag { errors += 1; break }
			delete(live[slot])
		}
		rng = rng * 1664525 + 1013904223
		block := make([]u8, int(8 + (rng >> 8) % 2048))
		for &b in block do b = u8(seed + u32(slot))
		live[slot] = block
	}
	for block in live do delete(block)
	return errors
}

// Worker side of the allocator race: alloc_stress until main sets Stop.
@(export)
alloc_run :: proc "contextless" (seed: u32) -> u32 {
	errors: u32 = 0
	for intrinsics.atomic_load(&alloc_control) == .Running {
		errors += alloc_stress(64, seed)
		intrinsics.atomic_add(&alloc_worker_rounds, 1)
	}
	return errors
}

// memory.atomic.wait32 with a zero timeout on a word that equals `expected`: on the browser main
// thread this must trap, which is what the allocator's lock_slow and __wasm_init_memory do.
@(export)
wait_probe :: proc "contextless" (addr: ^u32, expected: u32) -> u32 {
	return intrinsics.wasm_memory_atomic_wait32(addr, expected, 0)
}

@(export)
memory_grow_pages :: proc "contextless" (delta: u32) -> i32 {
	return i32(intrinsics.wasm_memory_grow(0, uintptr(delta)))
}

@(export)
memory_pages :: proc "contextless" () -> u32 {
	return u32(intrinsics.wasm_memory_size(0))
}

@(export)
poke_u32 :: proc "contextless" (addr: ^u32, value: u32) {
	intrinsics.atomic_store(addr, value)
}

@(export)
peek_u32 :: proc "contextless" (addr: ^u32) -> u32 {
	return intrinsics.atomic_load(addr)
}
