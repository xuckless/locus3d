// S2: main writes floats through a typed-array view; the worker instance reads them and writes results.
package spike

S2_CAPACITY :: 1024

s2_in: [S2_CAPACITY]f32
s2_out: [S2_CAPACITY]f32

// out[i] = in[i] * 2 + 1, and returns the sum of in[0..<n] so main can check both directions.
@(export)
s2_transform :: proc "contextless" (n: u32) -> f32 {
	sum: f32 = 0
	for i in 0 ..< min(int(n), S2_CAPACITY) {
		s2_out[i] = s2_in[i] * 2 + 1
		sum += s2_in[i]
	}
	return sum
}
