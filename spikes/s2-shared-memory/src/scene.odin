// S3 scene: the worker instance derives world matrices from animated local transforms; the main instance raycasts them.
package spike

import "base:intrinsics"
import "core:math"

OBJECT_COUNT :: 4096
BASE_RADIUS :: f32(0.5)
CANDIDATE_SLOTS :: 64

Mat4 :: [16]f32 // column-major, like Three.js Matrix4.elements

// Worker run state, written by main, polled by the worker each tick. One enum, one word.
Control :: enum u32 {
	Paused  = 0, // worker sleeps in memory.atomic.wait32 on this word
	Running = 1, // worker ticks as fast as it can
	Stop    = 2, // worker returns from scene_run to its JS event loop
}

// How the main instance reads the published world buffer.
Read_Mode :: enum u32 {
	Seqlock        = 0, // validated snapshot: retries if the worker touched the buffer mid-read
	Unsynchronized = 1, // negative control: plain reads, may tear
}

// One of the two world buffers. `seq` is odd while the worker writes it (seqlock).
World_Buffer :: struct {
	seq:    u32,
	gen:    u32,
	world:  [OBJECT_COUNT]Mat4,
	radius: [OBJECT_COUNT]f32,
}

Scene :: struct {
	control:         Control,
	latest:          u32, // generation of the most recently published buffer (buffer index = gen & 1)
	worker_checksum: f32, // keeps the worker's stack scratch observable so the optimizer cannot drop it
	buffers:         [2]World_Buffer,
}

Ray_Hit :: struct {
	index:   i32, // -1 = miss
	t:       f32,
	gen:     u32, // generation the answer was computed against
	retries: u32, // see query_raycast

}

scene: Scene

parent_of :: proc "contextless" (i: int) -> int {
	return i == 0 ? -1 : (i - 1) >> 2
}

// Local TRS for object i at generation gen: translation, rotation about Y, uniform scale.
// The test oracle in web/oracle.js mirrors this formula independently.
local_matrix :: proc "contextless" (i: int, gen: u32) -> (m: Mat4, scale: f32) {
	fi := f32(i)
	r := 2 + f32(i % 7)
	a := f32(gen % 64) * 0.37 + f32(i % 64) * 0.05
	scale = 0.9 + 0.1 * math.sin(f32(i % 13))
	c, s := math.cos(a) * scale, math.sin(a) * scale
	m = Mat4{
		c, 0, -s, 0,
		0, scale, 0, 0,
		s, 0, c, 0,
		math.cos(fi * 0.7) * r, math.sin(fi * 1.3) * 0.5, math.sin(fi * 0.7) * r, 1,
	}
	return
}

mat_mul :: proc "contextless" (a, b: Mat4) -> (out: Mat4) {
	for col in 0 ..< 4 {
		for row in 0 ..< 4 {
			sum: f32 = 0
			for k in 0 ..< 4 do sum += a[k * 4 + row] * b[col * 4 + k]
			out[col * 4 + row] = sum
		}
	}
	return
}

// Derives every world matrix for `gen` into buffer gen&1 under its seqlock, then publishes gen.
@(export)
scene_tick :: proc "contextless" (gen: u32) {
	buf := &scene.buffers[gen & 1]
	intrinsics.atomic_add(&buf.seq, 1) // odd: writing
	buf.gen = gen
	// Dynamically indexed scratch lives on the linear-memory stack, so a shared stack would clobber it.
	scratch: [8]Mat4
	checksum: f32 = 0
	for i in 0 ..< OBJECT_COUNT {
		slot := i & 7
		local, scale := local_matrix(i, gen)
		p := parent_of(i)
		if p < 0 {
			scratch[slot] = local
			buf.radius[i] = BASE_RADIUS * scale
		} else {
			scratch[slot] = mat_mul(buf.world[p], local)
			buf.radius[i] = buf.radius[p] * scale
		}
		buf.world[i] = scratch[slot]
		checksum += scratch[(slot + 1) & 7][12]
	}
	scene.worker_checksum = checksum
	intrinsics.atomic_add(&buf.seq, 1) // even: stable
	intrinsics.atomic_store(&scene.latest, gen)
	_ = intrinsics.wasm_memory_atomic_notify32(&scene.latest, max(u32))
}

// Worker loop: ticks while Running, sleeps on the control word while Paused, returns on Stop.
@(export)
scene_run :: proc "contextless" (first_gen: u32) -> u32 {
	gen := first_gen
	for {
		switch intrinsics.atomic_load(&scene.control) {
		case .Running:
			scene_tick(gen)
			gen += 1
		case .Paused:
			_ = intrinsics.wasm_memory_atomic_wait32((^u32)(&scene.control), u32(Control.Paused), -1)
		case .Stop:
			return gen
		}
	}
}

// Read-only query for the main instance: nearest ray/sphere hit against the latest published buffer.
@(export)
query_raycast :: proc "contextless" (ox, oy, oz, dx, dy, dz: f32, mode: Read_Mode, out: ^Ray_Hit) {
	retries: u32 = 0
	for {
		gen := intrinsics.atomic_load(&scene.latest)
		buf := &scene.buffers[gen & 1]
		seq_before := intrinsics.atomic_load(&buf.seq)
		if mode == .Seqlock && seq_before & 1 == 1 {
			retries += 1
			continue
		}
		buf_gen := buf.gen
		// Candidates kept in a dynamically indexed stack array (see scene_tick for why).
		candidates: [CANDIDATE_SLOTS]Ray_Hit
		count := 0
		for i in 0 ..< OBJECT_COUNT {
			m := &buf.world[i]
			lx, ly, lz := m[12] - ox, m[13] - oy, m[14] - oz
			b := lx * dx + ly * dy + lz * dz
			r := buf.radius[i]
			// r² - |L - b·d|² instead of b² - |L|² + r²: the latter cancels catastrophically in f32 at |L|~80.
			px, py, pz := lx - b * dx, ly - b * dy, lz - b * dz
			disc := r * r - (px * px + py * py + pz * pz)
			if disc < 0 do continue
			t := b - math.sqrt(disc)
			if t < 0 do continue
			slot := &candidates[count % CANDIDATE_SLOTS]
			if count < CANDIDATE_SLOTS || t < slot.t {
				slot^ = Ray_Hit{index = i32(i), t = t, gen = buf_gen}
			}
			count += 1
		}
		best := Ray_Hit{index = -1, gen = buf_gen}
		for k in 0 ..< min(count, CANDIDATE_SLOTS) {
			if best.index < 0 || candidates[k].t < best.t do best = candidates[k]
		}
		overlapped := intrinsics.atomic_load(&buf.seq) != seq_before
		if mode == .Seqlock && overlapped {
			retries += 1
			continue
		}
		// Seqlock: reads retried. Unsynchronized: 1 if this read overlapped a worker write (it was used anyway).
		best.retries = mode == .Seqlock ? retries : u32(overlapped)
		out^ = best
		return
	}
}
