// Frustum culling math, bit-identical to three.js (same f64 operations in the same order).
// Translated from three.js r187 src/math/Frustum.js (setFromProjectionMatrix, intersectsSphere), Plane.js
// (setComponents, normalize, distanceToPoint), Sphere.js (applyMatrix4), Matrix4.js (getMaxScaleOnAxis) and
// Vector3.js / Vector4.js (applyMatrix4).
package drawlist

import "core:math"
import "../abi"
import "../transform"

Real :: abi.Real
Matrix4 :: transform.Matrix4

Plane :: struct {
	normal:   [3]Real,
	constant: Real,
}

Frustum :: struct {
	planes: [6]Plane,
}

@(private)
plane :: proc "contextless" (x, y, z, w: Real) -> Plane {
	inverse_length := 1.0 / math.sqrt(x * x + y * y + z * z)
	return {normal = {x * inverse_length, y * inverse_length, z * inverse_length}, constant = w * inverse_length}
}

// Frustum.setFromProjectionMatrix(m, coordinateSystem, reversedDepth).
frustum_from_projection :: proc "contextless" (m: ^Matrix4, coordinate_system: abi.Coordinate_System, reversed_depth: bool) -> (f: Frustum) {
	me0, me1, me2, me3 := m[0], m[1], m[2], m[3]
	me4, me5, me6, me7 := m[4], m[5], m[6], m[7]
	me8, me9, me10, me11 := m[8], m[9], m[10], m[11]
	me12, me13, me14, me15 := m[12], m[13], m[14], m[15]
	f.planes[0] = plane(me3 - me0, me7 - me4, me11 - me8, me15 - me12)
	f.planes[1] = plane(me3 + me0, me7 + me4, me11 + me8, me15 + me12)
	f.planes[2] = plane(me3 + me1, me7 + me5, me11 + me9, me15 + me13)
	f.planes[3] = plane(me3 - me1, me7 - me5, me11 - me9, me15 - me13)
	if reversed_depth {
		f.planes[4] = plane(me2, me6, me10, me14)
		f.planes[5] = plane(me3 - me2, me7 - me6, me11 - me10, me15 - me14)
	} else {
		f.planes[4] = plane(me3 - me2, me7 - me6, me11 - me10, me15 - me14)
		if coordinate_system == .WebGPU {
			f.planes[5] = plane(me2, me6, me10, me14)
		} else {
			f.planes[5] = plane(me3 + me2, me7 + me6, me11 + me10, me15 + me14)
		}
	}
	return
}

// Frustum.intersectsSphere.
intersects_sphere :: proc "contextless" (f: ^Frustum, center: [3]Real, radius: Real) -> bool {
	neg_radius := -radius
	for &p in f.planes {
		distance := p.normal[0] * center[0] + p.normal[1] * center[1] + p.normal[2] * center[2] + p.constant
		if distance < neg_radius do return false
	}
	return true
}

// Vector3.applyMatrix4 (projective: divides by w).
apply_point :: proc "contextless" (e: ^Matrix4, v: [3]Real) -> [3]Real {
	x, y, z := v[0], v[1], v[2]
	w := 1 / (e[3] * x + e[7] * y + e[11] * z + e[15])
	return {(e[0] * x + e[4] * y + e[8] * z + e[12]) * w, (e[1] * x + e[5] * y + e[9] * z + e[13]) * w, (e[2] * x + e[6] * y + e[10] * z + e[14]) * w}
}

// Vector4.applyMatrix4.
apply_vector4 :: proc "contextless" (e: ^Matrix4, v: [4]Real) -> [4]Real {
	x, y, z, w := v[0], v[1], v[2], v[3]
	return {
		e[0] * x + e[4] * y + e[8] * z + e[12] * w,
		e[1] * x + e[5] * y + e[9] * z + e[13] * w,
		e[2] * x + e[6] * y + e[10] * z + e[14] * w,
		e[3] * x + e[7] * y + e[11] * z + e[15] * w,
	}
}

// Matrix4.getMaxScaleOnAxis.
max_scale_on_axis :: proc "contextless" (te: ^Matrix4) -> Real {
	sx := te[0] * te[0] + te[1] * te[1] + te[2] * te[2]
	sy := te[4] * te[4] + te[5] * te[5] + te[6] * te[6]
	sz := te[8] * te[8] + te[9] * te[9] + te[10] * te[10]
	return math.sqrt(js_max(js_max(sx, sy), sz))
}

// Frustum.intersectsObject for a mesh: the geometry's bounding sphere moved by the world matrix (Sphere.applyMatrix4).
intersects_bounds :: proc "contextless" (f: ^Frustum, world: ^Matrix4, bounds: [4]Real) -> bool {
	return intersects_sphere(f, apply_point(world, {bounds[0], bounds[1], bounds[2]}), bounds[3] * max_scale_on_axis(world))
}

// Matrix4.determinant (three's operation order); a negative world determinant flips the front face.
determinant :: proc "contextless" (te: ^Matrix4) -> Real {
	n11, n12, n13, n14 := te[0], te[4], te[8], te[12]
	n21, n22, n23, n24 := te[1], te[5], te[9], te[13]
	n31, n32, n33, n34 := te[2], te[6], te[10], te[14]
	n41, n42, n43, n44 := te[3], te[7], te[11], te[15]
	t11 := n23 * n34 - n24 * n33
	t12 := n22 * n34 - n24 * n32
	t13 := n22 * n33 - n23 * n32
	t21 := n21 * n34 - n24 * n31
	t22 := n21 * n33 - n23 * n31
	t23 := n21 * n32 - n22 * n31
	return n11 * (n42 * t11 - n43 * t12 + n44 * t13) - n12 * (n41 * t11 - n43 * t21 + n44 * t22) + n13 * (n41 * t12 - n42 * t21 + n44 * t23) - n14 * (n41 * t13 - n42 * t22 + n43 * t23)
}
