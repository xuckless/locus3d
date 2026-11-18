// Matrix4 operations the engine and queries need, bit-identical to three.js: same f64 operations in the same order.
// Translated from three.js r187 src/math/Matrix4.js (compose, multiplyMatrices, invert).
package transform

import "../abi"

Real :: abi.Real

// Column-major, in three's `Matrix4.elements` order.
Matrix4 :: [16]Real

IDENTITY :: Matrix4{1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1}

// Matrix4.compose(position, quaternion, scale); quaternion is x, y, z, w.
compose :: proc "contextless" (position: [3]Real, quaternion: [4]Real, scale: [3]Real) -> (te: Matrix4) {
	x, y, z, w := quaternion[0], quaternion[1], quaternion[2], quaternion[3]
	x2, y2, z2 := x + x, y + y, z + z
	xx, xy, xz := x * x2, x * y2, x * z2
	yy, yz, zz := y * y2, y * z2, z * z2
	wx, wy, wz := w * x2, w * y2, w * z2
	sx, sy, sz := scale[0], scale[1], scale[2]

	te[0] = (1 - (yy + zz)) * sx
	te[1] = (xy + wz) * sx
	te[2] = (xz - wy) * sx
	te[3] = 0

	te[4] = (xy - wz) * sy
	te[5] = (1 - (xx + zz)) * sy
	te[6] = (yz + wx) * sy
	te[7] = 0

	te[8] = (xz + wy) * sz
	te[9] = (yz - wx) * sz
	te[10] = (1 - (xx + yy)) * sz
	te[11] = 0

	te[12] = position[0]
	te[13] = position[1]
	te[14] = position[2]
	te[15] = 1
	return
}

// Matrix4.multiplyMatrices(a, b): a × b.
multiply :: proc "contextless" (ae, be: ^Matrix4) -> (te: Matrix4) {
	a11, a12, a13, a14 := ae[0], ae[4], ae[8], ae[12]
	a21, a22, a23, a24 := ae[1], ae[5], ae[9], ae[13]
	a31, a32, a33, a34 := ae[2], ae[6], ae[10], ae[14]
	a41, a42, a43, a44 := ae[3], ae[7], ae[11], ae[15]

	b11, b12, b13, b14 := be[0], be[4], be[8], be[12]
	b21, b22, b23, b24 := be[1], be[5], be[9], be[13]
	b31, b32, b33, b34 := be[2], be[6], be[10], be[14]
	b41, b42, b43, b44 := be[3], be[7], be[11], be[15]

	te[0] = a11 * b11 + a12 * b21 + a13 * b31 + a14 * b41
	te[4] = a11 * b12 + a12 * b22 + a13 * b32 + a14 * b42
	te[8] = a11 * b13 + a12 * b23 + a13 * b33 + a14 * b43
	te[12] = a11 * b14 + a12 * b24 + a13 * b34 + a14 * b44

	te[1] = a21 * b11 + a22 * b21 + a23 * b31 + a24 * b41
	te[5] = a21 * b12 + a22 * b22 + a23 * b32 + a24 * b42
	te[9] = a21 * b13 + a22 * b23 + a23 * b33 + a24 * b43
	te[13] = a21 * b14 + a22 * b24 + a23 * b34 + a24 * b44

	te[2] = a31 * b11 + a32 * b21 + a33 * b31 + a34 * b41
	te[6] = a31 * b12 + a32 * b22 + a33 * b32 + a34 * b42
	te[10] = a31 * b13 + a32 * b23 + a33 * b33 + a34 * b43
	te[14] = a31 * b14 + a32 * b24 + a33 * b34 + a34 * b44

	te[3] = a41 * b11 + a42 * b21 + a43 * b31 + a44 * b41
	te[7] = a41 * b12 + a42 * b22 + a43 * b32 + a44 * b42
	te[11] = a41 * b13 + a42 * b23 + a43 * b33 + a44 * b43
	te[15] = a41 * b14 + a42 * b24 + a43 * b34 + a44 * b44
	return
}

// Matrix4.invert(): the all-zero matrix when the determinant is 0.
invert :: proc "contextless" (te: Matrix4) -> (out: Matrix4) {
	n11, n21, n31, n41 := te[0], te[1], te[2], te[3]
	n12, n22, n32, n42 := te[4], te[5], te[6], te[7]
	n13, n23, n33, n43 := te[8], te[9], te[10], te[11]
	n14, n24, n34, n44 := te[12], te[13], te[14], te[15]

	t1 := n11 * n22 - n21 * n12
	t2 := n11 * n32 - n31 * n12
	t3 := n11 * n42 - n41 * n12
	t4 := n21 * n32 - n31 * n22
	t5 := n21 * n42 - n41 * n22
	t6 := n31 * n42 - n41 * n32
	t7 := n13 * n24 - n23 * n14
	t8 := n13 * n34 - n33 * n14
	t9 := n13 * n44 - n43 * n14
	t10 := n23 * n34 - n33 * n24
	t11 := n23 * n44 - n43 * n24
	t12 := n33 * n44 - n43 * n34

	det := t1 * t12 - t2 * t11 + t3 * t10 + t4 * t9 - t5 * t8 + t6 * t7
	if det == 0 do return {}
	det_inv := 1 / det

	out[0] = (n22 * t12 - n32 * t11 + n42 * t10) * det_inv
	out[1] = (n31 * t11 - n21 * t12 - n41 * t10) * det_inv
	out[2] = (n24 * t6 - n34 * t5 + n44 * t4) * det_inv
	out[3] = (n33 * t5 - n23 * t6 - n43 * t4) * det_inv

	out[4] = (n32 * t9 - n12 * t12 - n42 * t8) * det_inv
	out[5] = (n11 * t12 - n31 * t9 + n41 * t8) * det_inv
	out[6] = (n34 * t3 - n14 * t6 - n44 * t2) * det_inv
	out[7] = (n13 * t6 - n33 * t3 + n43 * t2) * det_inv

	out[8] = (n12 * t11 - n22 * t9 + n42 * t7) * det_inv
	out[9] = (n21 * t9 - n11 * t11 - n41 * t7) * det_inv
	out[10] = (n14 * t5 - n24 * t3 + n44 * t1) * det_inv
	out[11] = (n23 * t3 - n13 * t5 - n43 * t1) * det_inv

	out[12] = (n22 * t8 - n12 * t10 - n32 * t7) * det_inv
	out[13] = (n11 * t10 - n21 * t8 + n31 * t7) * det_inv
	out[14] = (n24 * t2 - n14 * t4 - n34 * t1) * det_inv
	out[15] = (n13 * t4 - n23 * t2 + n33 * t1) * det_inv
	return
}
