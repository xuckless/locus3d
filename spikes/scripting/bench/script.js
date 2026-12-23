// The benchmark's script: a real maths library plus enemy behaviour, about 1100 lines.
// MathUtils, Quaternion and Vector3 are three.js r187 src/math, comments removed.
// Copyright 2010-2026 three.js authors, MIT licence: https://github.com/mrdoob/three.js/blob/r187/LICENSE
const warn = () => {};
const _lut = [ '00', '01', '02', '03', '04', '05', '06', '07', '08', '09', '0a', '0b', '0c', '0d', '0e', '0f', '10', '11', '12', '13', '14', '15', '16', '17', '18', '19', '1a', '1b', '1c', '1d', '1e', '1f', '20', '21', '22', '23', '24', '25', '26', '27', '28', '29', '2a', '2b', '2c', '2d', '2e', '2f', '30', '31', '32', '33', '34', '35', '36', '37', '38', '39', '3a', '3b', '3c', '3d', '3e', '3f', '40', '41', '42', '43', '44', '45', '46', '47', '48', '49', '4a', '4b', '4c', '4d', '4e', '4f', '50', '51', '52', '53', '54', '55', '56', '57', '58', '59', '5a', '5b', '5c', '5d', '5e', '5f', '60', '61', '62', '63', '64', '65', '66', '67', '68', '69', '6a', '6b', '6c', '6d', '6e', '6f', '70', '71', '72', '73', '74', '75', '76', '77', '78', '79', '7a', '7b', '7c', '7d', '7e', '7f', '80', '81', '82', '83', '84', '85', '86', '87', '88', '89', '8a', '8b', '8c', '8d', '8e', '8f', '90', '91', '92', '93', '94', '95', '96', '97', '98', '99', '9a', '9b', '9c', '9d', '9e', '9f', 'a0', 'a1', 'a2', 'a3', 'a4', 'a5', 'a6', 'a7', 'a8', 'a9', 'aa', 'ab', 'ac', 'ad', 'ae', 'af', 'b0', 'b1', 'b2', 'b3', 'b4', 'b5', 'b6', 'b7', 'b8', 'b9', 'ba', 'bb', 'bc', 'bd', 'be', 'bf', 'c0', 'c1', 'c2', 'c3', 'c4', 'c5', 'c6', 'c7', 'c8', 'c9', 'ca', 'cb', 'cc', 'cd', 'ce', 'cf', 'd0', 'd1', 'd2', 'd3', 'd4', 'd5', 'd6', 'd7', 'd8', 'd9', 'da', 'db', 'dc', 'dd', 'de', 'df', 'e0', 'e1', 'e2', 'e3', 'e4', 'e5', 'e6', 'e7', 'e8', 'e9', 'ea', 'eb', 'ec', 'ed', 'ee', 'ef', 'f0', 'f1', 'f2', 'f3', 'f4', 'f5', 'f6', 'f7', 'f8', 'f9', 'fa', 'fb', 'fc', 'fd', 'fe', 'ff' ];
let _seed = 1234567;
const DEG2RAD = Math.PI / 180;
const RAD2DEG = 180 / Math.PI;
function generateUUID() {
	const d0 = Math.random() * 0xffffffff | 0;
	const d1 = Math.random() * 0xffffffff | 0;
	const d2 = Math.random() * 0xffffffff | 0;
	const d3 = Math.random() * 0xffffffff | 0;
	const uuid = _lut[ d0 & 0xff ] + _lut[ d0 >> 8 & 0xff ] + _lut[ d0 >> 16 & 0xff ] + _lut[ d0 >> 24 & 0xff ] + '-' +
			_lut[ d1 & 0xff ] + _lut[ d1 >> 8 & 0xff ] + '-' + _lut[ d1 >> 16 & 0x0f | 0x40 ] + _lut[ d1 >> 24 & 0xff ] + '-' +
			_lut[ d2 & 0x3f | 0x80 ] + _lut[ d2 >> 8 & 0xff ] + '-' + _lut[ d2 >> 16 & 0xff ] + _lut[ d2 >> 24 & 0xff ] +
			_lut[ d3 & 0xff ] + _lut[ d3 >> 8 & 0xff ] + _lut[ d3 >> 16 & 0xff ] + _lut[ d3 >> 24 & 0xff ];
	return uuid.toLowerCase();
}
function clamp( value, min, max ) {
	return Math.max( min, Math.min( max, value ) );
}
function euclideanModulo( n, m ) {
	return ( ( n % m ) + m ) % m;
}
function mapLinear( x, a1, a2, b1, b2 ) {
	return b1 + ( x - a1 ) * ( b2 - b1 ) / ( a2 - a1 );
}
function inverseLerp( x, y, value ) {
	if ( x !== y ) {
		return ( value - x ) / ( y - x );
	} else {
		return 0;
	}
}
function lerp( x, y, t ) {
	return ( 1 - t ) * x + t * y;
}
function damp( x, y, lambda, dt ) {
	return lerp( x, y, 1 - Math.exp( - lambda * dt ) );
}
function pingpong( x, length = 1 ) {
	return length - Math.abs( euclideanModulo( x, length * 2 ) - length );
}
function smoothstep( x, min, max ) {
	if ( x <= min ) return 0;
	if ( x >= max ) return 1;
	x = ( x - min ) / ( max - min );
	return x * x * ( 3 - 2 * x );
}
function smootherstep( x, min, max ) {
	if ( x <= min ) return 0;
	if ( x >= max ) return 1;
	x = ( x - min ) / ( max - min );
	return x * x * x * ( x * ( x * 6 - 15 ) + 10 );
}
function randInt( low, high ) {
	return low + Math.floor( Math.random() * ( high - low + 1 ) );
}
function randFloat( low, high ) {
	return low + Math.random() * ( high - low );
}
function randFloatSpread( range ) {
	return range * ( 0.5 - Math.random() );
}
function seededRandom( s ) {
	if ( s !== undefined ) _seed = s;
	let t = _seed += 0x6D2B79F5;
	t = Math.imul( t ^ t >>> 15, t | 1 );
	t ^= t + Math.imul( t ^ t >>> 7, t | 61 );
	return ( ( t ^ t >>> 14 ) >>> 0 ) / 4294967296;
}
function degToRad( degrees ) {
	return degrees * DEG2RAD;
}
function radToDeg( radians ) {
	return radians * RAD2DEG;
}
function isPowerOfTwo( value ) {
	return value > 0 && Number.isInteger( value ) && 2 ** Math.round( Math.log2( value ) ) === value;
}
function ceilPowerOfTwo( value ) {
	return Math.pow( 2, Math.ceil( Math.log( value ) / Math.LN2 ) );
}
function floorPowerOfTwo( value ) {
	return Math.pow( 2, Math.floor( Math.log( value ) / Math.LN2 ) );
}
function setQuaternionFromProperEuler( q, a, b, c, order ) {
	const cos = Math.cos;
	const sin = Math.sin;
	const c2 = cos( b / 2 );
	const s2 = sin( b / 2 );
	const c13 = cos( ( a + c ) / 2 );
	const s13 = sin( ( a + c ) / 2 );
	const c1_3 = cos( ( a - c ) / 2 );
	const s1_3 = sin( ( a - c ) / 2 );
	const c3_1 = cos( ( c - a ) / 2 );
	const s3_1 = sin( ( c - a ) / 2 );
	switch ( order ) {
		case 'XYX':
			q.set( c2 * s13, s2 * c1_3, s2 * s1_3, c2 * c13 );
			break;
		case 'YZY':
			q.set( s2 * s1_3, c2 * s13, s2 * c1_3, c2 * c13 );
			break;
		case 'ZXZ':
			q.set( s2 * c1_3, s2 * s1_3, c2 * s13, c2 * c13 );
			break;
		case 'XZX':
			q.set( c2 * s13, s2 * s3_1, s2 * c3_1, c2 * c13 );
			break;
		case 'YXY':
			q.set( s2 * c3_1, c2 * s13, s2 * s3_1, c2 * c13 );
			break;
		case 'ZYZ':
			q.set( s2 * s3_1, s2 * c3_1, c2 * s13, c2 * c13 );
			break;
		default:
			warn( 'MathUtils: .setQuaternionFromProperEuler() encountered an unknown order: ' + order );
	}
}
function getNormalizationScale( array ) {
	switch ( array.constructor ) {
		case Uint32Array:
			return 4294967295.0;
		case Uint16Array:
			return 65535.0;
		case Uint8Array:
		case Uint8ClampedArray:
			return 255.0;
		case Int32Array:
			return 2147483647.0;
		case Int16Array:
			return 32767.0;
		case Int8Array:
			return 127.0;
		default:
			return undefined;
	}
}
function denormalize( value, array ) {
	if ( array.constructor === Float32Array ) return value;
	const scale = getNormalizationScale( array );
	if ( scale === undefined ) throw new Error( 'THREE.MathUtils: Invalid component type.' );
	return Math.max( value / scale, - 1.0 );
}
function normalize( value, array ) {
	if ( array.constructor === Float32Array ) return value;
	const scale = getNormalizationScale( array );
	if ( scale === undefined ) throw new Error( 'THREE.MathUtils: Invalid component type.' );
	return Math.round( value * scale );
}
const MathUtils = {
	DEG2RAD: DEG2RAD,
	RAD2DEG: RAD2DEG,
	generateUUID: generateUUID,
	clamp: clamp,
	euclideanModulo: euclideanModulo,
	mapLinear: mapLinear,
	inverseLerp: inverseLerp,
	lerp: lerp,
	damp: damp,
	pingpong: pingpong,
	smoothstep: smoothstep,
	smootherstep: smootherstep,
	randInt: randInt,
	randFloat: randFloat,
	randFloatSpread: randFloatSpread,
	seededRandom: seededRandom,
	degToRad: degToRad,
	radToDeg: radToDeg,
	isPowerOfTwo: isPowerOfTwo,
	ceilPowerOfTwo: ceilPowerOfTwo,
	floorPowerOfTwo: floorPowerOfTwo,
	setQuaternionFromProperEuler: setQuaternionFromProperEuler,
	normalize: normalize,
	denormalize: denormalize
};
class Quaternion {
	constructor( x = 0, y = 0, z = 0, w = 1 ) {
		this.isQuaternion = true;
		this._x = x;
		this._y = y;
		this._z = z;
		this._w = w;
	}
	static slerpFlat( dst, dstOffset, src0, srcOffset0, src1, srcOffset1, t ) {
		let x0 = src0[ srcOffset0 + 0 ],
			y0 = src0[ srcOffset0 + 1 ],
			z0 = src0[ srcOffset0 + 2 ],
			w0 = src0[ srcOffset0 + 3 ];
		let x1 = src1[ srcOffset1 + 0 ],
			y1 = src1[ srcOffset1 + 1 ],
			z1 = src1[ srcOffset1 + 2 ],
			w1 = src1[ srcOffset1 + 3 ];
		if ( w0 !== w1 || x0 !== x1 || y0 !== y1 || z0 !== z1 ) {
			let dot = x0 * x1 + y0 * y1 + z0 * z1 + w0 * w1;
			if ( dot < 0 ) {
				x1 = - x1;
				y1 = - y1;
				z1 = - z1;
				w1 = - w1;
				dot = - dot;
			}
			let s = 1 - t;
			if ( dot < 0.9995 ) {
				const theta = Math.acos( dot );
				const sin = Math.sin( theta );
				s = Math.sin( s * theta ) / sin;
				t = Math.sin( t * theta ) / sin;
				x0 = x0 * s + x1 * t;
				y0 = y0 * s + y1 * t;
				z0 = z0 * s + z1 * t;
				w0 = w0 * s + w1 * t;
			} else {
				x0 = x0 * s + x1 * t;
				y0 = y0 * s + y1 * t;
				z0 = z0 * s + z1 * t;
				w0 = w0 * s + w1 * t;
				const f = 1 / Math.sqrt( x0 * x0 + y0 * y0 + z0 * z0 + w0 * w0 );
				x0 *= f;
				y0 *= f;
				z0 *= f;
				w0 *= f;
			}
		}
		dst[ dstOffset ] = x0;
		dst[ dstOffset + 1 ] = y0;
		dst[ dstOffset + 2 ] = z0;
		dst[ dstOffset + 3 ] = w0;
	}
	static multiplyQuaternionsFlat( dst, dstOffset, src0, srcOffset0, src1, srcOffset1 ) {
		const x0 = src0[ srcOffset0 ];
		const y0 = src0[ srcOffset0 + 1 ];
		const z0 = src0[ srcOffset0 + 2 ];
		const w0 = src0[ srcOffset0 + 3 ];
		const x1 = src1[ srcOffset1 ];
		const y1 = src1[ srcOffset1 + 1 ];
		const z1 = src1[ srcOffset1 + 2 ];
		const w1 = src1[ srcOffset1 + 3 ];
		dst[ dstOffset ] = x0 * w1 + w0 * x1 + y0 * z1 - z0 * y1;
		dst[ dstOffset + 1 ] = y0 * w1 + w0 * y1 + z0 * x1 - x0 * z1;
		dst[ dstOffset + 2 ] = z0 * w1 + w0 * z1 + x0 * y1 - y0 * x1;
		dst[ dstOffset + 3 ] = w0 * w1 - x0 * x1 - y0 * y1 - z0 * z1;
		return dst;
	}
	get x() {
		return this._x;
	}
	set x( value ) {
		this._x = value;
		this._onChangeCallback();
	}
	get y() {
		return this._y;
	}
	set y( value ) {
		this._y = value;
		this._onChangeCallback();
	}
	get z() {
		return this._z;
	}
	set z( value ) {
		this._z = value;
		this._onChangeCallback();
	}
	get w() {
		return this._w;
	}
	set w( value ) {
		this._w = value;
		this._onChangeCallback();
	}
	set( x, y, z, w ) {
		this._x = x;
		this._y = y;
		this._z = z;
		this._w = w;
		this._onChangeCallback();
		return this;
	}
	clone() {
		return new this.constructor( this._x, this._y, this._z, this._w );
	}
	copy( quaternion ) {
		this._x = quaternion.x;
		this._y = quaternion.y;
		this._z = quaternion.z;
		this._w = quaternion.w;
		this._onChangeCallback();
		return this;
	}
	setFromEuler( euler, update = true ) {
		const x = euler._x, y = euler._y, z = euler._z, order = euler._order;
		const cos = Math.cos;
		const sin = Math.sin;
		const c1 = cos( x / 2 );
		const c2 = cos( y / 2 );
		const c3 = cos( z / 2 );
		const s1 = sin( x / 2 );
		const s2 = sin( y / 2 );
		const s3 = sin( z / 2 );
		switch ( order ) {
			case 'XYZ':
				this._x = s1 * c2 * c3 + c1 * s2 * s3;
				this._y = c1 * s2 * c3 - s1 * c2 * s3;
				this._z = c1 * c2 * s3 + s1 * s2 * c3;
				this._w = c1 * c2 * c3 - s1 * s2 * s3;
				break;
			case 'YXZ':
				this._x = s1 * c2 * c3 + c1 * s2 * s3;
				this._y = c1 * s2 * c3 - s1 * c2 * s3;
				this._z = c1 * c2 * s3 - s1 * s2 * c3;
				this._w = c1 * c2 * c3 + s1 * s2 * s3;
				break;
			case 'ZXY':
				this._x = s1 * c2 * c3 - c1 * s2 * s3;
				this._y = c1 * s2 * c3 + s1 * c2 * s3;
				this._z = c1 * c2 * s3 + s1 * s2 * c3;
				this._w = c1 * c2 * c3 - s1 * s2 * s3;
				break;
			case 'ZYX':
				this._x = s1 * c2 * c3 - c1 * s2 * s3;
				this._y = c1 * s2 * c3 + s1 * c2 * s3;
				this._z = c1 * c2 * s3 - s1 * s2 * c3;
				this._w = c1 * c2 * c3 + s1 * s2 * s3;
				break;
			case 'YZX':
				this._x = s1 * c2 * c3 + c1 * s2 * s3;
				this._y = c1 * s2 * c3 + s1 * c2 * s3;
				this._z = c1 * c2 * s3 - s1 * s2 * c3;
				this._w = c1 * c2 * c3 - s1 * s2 * s3;
				break;
			case 'XZY':
				this._x = s1 * c2 * c3 - c1 * s2 * s3;
				this._y = c1 * s2 * c3 - s1 * c2 * s3;
				this._z = c1 * c2 * s3 + s1 * s2 * c3;
				this._w = c1 * c2 * c3 + s1 * s2 * s3;
				break;
			default:
				warn( 'Quaternion: .setFromEuler() encountered an unknown order: ' + order );
		}
		if ( update === true ) this._onChangeCallback();
		return this;
	}
	setFromAxisAngle( axis, angle ) {
		const halfAngle = angle / 2, s = Math.sin( halfAngle );
		this._x = axis.x * s;
		this._y = axis.y * s;
		this._z = axis.z * s;
		this._w = Math.cos( halfAngle );
		this._onChangeCallback();
		return this;
	}
	setFromRotationMatrix( m ) {
		const te = m.elements,
			m11 = te[ 0 ], m12 = te[ 4 ], m13 = te[ 8 ],
			m21 = te[ 1 ], m22 = te[ 5 ], m23 = te[ 9 ],
			m31 = te[ 2 ], m32 = te[ 6 ], m33 = te[ 10 ],
			trace = m11 + m22 + m33;
		if ( trace > 0 ) {
			const s = 0.5 / Math.sqrt( trace + 1.0 );
			this._w = 0.25 / s;
			this._x = ( m32 - m23 ) * s;
			this._y = ( m13 - m31 ) * s;
			this._z = ( m21 - m12 ) * s;
		} else if ( m11 > m22 && m11 > m33 ) {
			const s = 2.0 * Math.sqrt( 1.0 + m11 - m22 - m33 );
			this._w = ( m32 - m23 ) / s;
			this._x = 0.25 * s;
			this._y = ( m12 + m21 ) / s;
			this._z = ( m13 + m31 ) / s;
		} else if ( m22 > m33 ) {
			const s = 2.0 * Math.sqrt( 1.0 + m22 - m11 - m33 );
			this._w = ( m13 - m31 ) / s;
			this._x = ( m12 + m21 ) / s;
			this._y = 0.25 * s;
			this._z = ( m23 + m32 ) / s;
		} else {
			const s = 2.0 * Math.sqrt( 1.0 + m33 - m11 - m22 );
			this._w = ( m21 - m12 ) / s;
			this._x = ( m13 + m31 ) / s;
			this._y = ( m23 + m32 ) / s;
			this._z = 0.25 * s;
		}
		this._onChangeCallback();
		return this;
	}
	setFromUnitVectors( vFrom, vTo ) {
		let r = vFrom.dot( vTo ) + 1;
		if ( r < 1e-8 ) { // the epsilon value has been discussed in #31286
			r = 0;
			if ( Math.abs( vFrom.x ) > Math.abs( vFrom.z ) ) {
				this._x = - vFrom.y;
				this._y = vFrom.x;
				this._z = 0;
				this._w = r;
			} else {
				this._x = 0;
				this._y = - vFrom.z;
				this._z = vFrom.y;
				this._w = r;
			}
		} else {
			this._x = vFrom.y * vTo.z - vFrom.z * vTo.y;
			this._y = vFrom.z * vTo.x - vFrom.x * vTo.z;
			this._z = vFrom.x * vTo.y - vFrom.y * vTo.x;
			this._w = r;
		}
		return this.normalize();
	}
	angleTo( q ) {
		return 2 * Math.acos( Math.abs( clamp( this.dot( q ), - 1, 1 ) ) );
	}
	rotateTowards( q, step ) {
		const angle = this.angleTo( q );
		if ( angle === 0 ) return this;
		const t = Math.min( 1, step / angle );
		this.slerp( q, t );
		return this;
	}
	identity() {
		return this.set( 0, 0, 0, 1 );
	}
	invert() {
		return this.conjugate();
	}
	conjugate() {
		this._x *= - 1;
		this._y *= - 1;
		this._z *= - 1;
		this._onChangeCallback();
		return this;
	}
	dot( v ) {
		return this._x * v._x + this._y * v._y + this._z * v._z + this._w * v._w;
	}
	lengthSq() {
		return this._x * this._x + this._y * this._y + this._z * this._z + this._w * this._w;
	}
	length() {
		return Math.sqrt( this._x * this._x + this._y * this._y + this._z * this._z + this._w * this._w );
	}
	normalize() {
		let l = this.length();
		if ( l === 0 ) {
			this._x = 0;
			this._y = 0;
			this._z = 0;
			this._w = 1;
		} else {
			l = 1 / l;
			this._x = this._x * l;
			this._y = this._y * l;
			this._z = this._z * l;
			this._w = this._w * l;
		}
		this._onChangeCallback();
		return this;
	}
	multiply( q ) {
		return this.multiplyQuaternions( this, q );
	}
	premultiply( q ) {
		return this.multiplyQuaternions( q, this );
	}
	multiplyQuaternions( a, b ) {
		const qax = a._x, qay = a._y, qaz = a._z, qaw = a._w;
		const qbx = b._x, qby = b._y, qbz = b._z, qbw = b._w;
		this._x = qax * qbw + qaw * qbx + qay * qbz - qaz * qby;
		this._y = qay * qbw + qaw * qby + qaz * qbx - qax * qbz;
		this._z = qaz * qbw + qaw * qbz + qax * qby - qay * qbx;
		this._w = qaw * qbw - qax * qbx - qay * qby - qaz * qbz;
		this._onChangeCallback();
		return this;
	}
	slerp( qb, t ) {
		let x = qb._x, y = qb._y, z = qb._z, w = qb._w;
		let dot = this.dot( qb );
		if ( dot < 0 ) {
			x = - x;
			y = - y;
			z = - z;
			w = - w;
			dot = - dot;
		}
		let s = 1 - t;
		if ( dot < 0.9995 ) {
			const theta = Math.acos( dot );
			const sin = Math.sin( theta );
			s = Math.sin( s * theta ) / sin;
			t = Math.sin( t * theta ) / sin;
			this._x = this._x * s + x * t;
			this._y = this._y * s + y * t;
			this._z = this._z * s + z * t;
			this._w = this._w * s + w * t;
			this._onChangeCallback();
		} else {
			this._x = this._x * s + x * t;
			this._y = this._y * s + y * t;
			this._z = this._z * s + z * t;
			this._w = this._w * s + w * t;
			this.normalize(); // normalize calls _onChangeCallback()
		}
		return this;
	}
	slerpQuaternions( qa, qb, t ) {
		return this.copy( qa ).slerp( qb, t );
	}
	random() {
		const theta1 = 2 * Math.PI * Math.random();
		const theta2 = 2 * Math.PI * Math.random();
		const x0 = Math.random();
		const r1 = Math.sqrt( 1 - x0 );
		const r2 = Math.sqrt( x0 );
		return this.set(
			r1 * Math.sin( theta1 ),
			r1 * Math.cos( theta1 ),
			r2 * Math.sin( theta2 ),
			r2 * Math.cos( theta2 ),
		);
	}
	equals( quaternion ) {
		return ( quaternion._x === this._x ) && ( quaternion._y === this._y ) && ( quaternion._z === this._z ) && ( quaternion._w === this._w );
	}
	fromArray( array, offset = 0 ) {
		this._x = array[ offset ];
		this._y = array[ offset + 1 ];
		this._z = array[ offset + 2 ];
		this._w = array[ offset + 3 ];
		this._onChangeCallback();
		return this;
	}
	toArray( array = [], offset = 0 ) {
		array[ offset ] = this._x;
		array[ offset + 1 ] = this._y;
		array[ offset + 2 ] = this._z;
		array[ offset + 3 ] = this._w;
		return array;
	}
	fromBufferAttribute( attribute, index ) {
		this._x = attribute.getX( index );
		this._y = attribute.getY( index );
		this._z = attribute.getZ( index );
		this._w = attribute.getW( index );
		this._onChangeCallback();
		return this;
	}
	toJSON() {
		return this.toArray();
	}
	_onChange( callback ) {
		this._onChangeCallback = callback;
		return this;
	}
	_onChangeCallback() {}
	*[ Symbol.iterator ]() {
		yield this._x;
		yield this._y;
		yield this._z;
		yield this._w;
	}
}
class Vector3 {
	static {
		this.prototype.isVector3 = true;
	}
	constructor( x = 0, y = 0, z = 0 ) {
		this.x = x;
		this.y = y;
		this.z = z;
	}
	set( x, y, z ) {
		if ( z === undefined ) z = this.z; // sprite.scale.set(x,y)
		this.x = x;
		this.y = y;
		this.z = z;
		return this;
	}
	setScalar( scalar ) {
		this.x = scalar;
		this.y = scalar;
		this.z = scalar;
		return this;
	}
	setX( x ) {
		this.x = x;
		return this;
	}
	setY( y ) {
		this.y = y;
		return this;
	}
	setZ( z ) {
		this.z = z;
		return this;
	}
	setComponent( index, value ) {
		switch ( index ) {
			case 0: this.x = value; break;
			case 1: this.y = value; break;
			case 2: this.z = value; break;
			default: throw new Error( 'THREE.Vector3: index is out of range: ' + index );
		}
		return this;
	}
	getComponent( index ) {
		switch ( index ) {
			case 0: return this.x;
			case 1: return this.y;
			case 2: return this.z;
			default: throw new Error( 'THREE.Vector3: index is out of range: ' + index );
		}
	}
	clone() {
		return new this.constructor( this.x, this.y, this.z );
	}
	copy( v ) {
		this.x = v.x;
		this.y = v.y;
		this.z = v.z;
		return this;
	}
	add( v ) {
		this.x += v.x;
		this.y += v.y;
		this.z += v.z;
		return this;
	}
	addScalar( s ) {
		this.x += s;
		this.y += s;
		this.z += s;
		return this;
	}
	addVectors( a, b ) {
		this.x = a.x + b.x;
		this.y = a.y + b.y;
		this.z = a.z + b.z;
		return this;
	}
	addScaledVector( v, s ) {
		this.x += v.x * s;
		this.y += v.y * s;
		this.z += v.z * s;
		return this;
	}
	sub( v ) {
		this.x -= v.x;
		this.y -= v.y;
		this.z -= v.z;
		return this;
	}
	subScalar( s ) {
		this.x -= s;
		this.y -= s;
		this.z -= s;
		return this;
	}
	subVectors( a, b ) {
		this.x = a.x - b.x;
		this.y = a.y - b.y;
		this.z = a.z - b.z;
		return this;
	}
	multiply( v ) {
		this.x *= v.x;
		this.y *= v.y;
		this.z *= v.z;
		return this;
	}
	multiplyScalar( scalar ) {
		this.x *= scalar;
		this.y *= scalar;
		this.z *= scalar;
		return this;
	}
	multiplyVectors( a, b ) {
		this.x = a.x * b.x;
		this.y = a.y * b.y;
		this.z = a.z * b.z;
		return this;
	}
	applyEuler( euler ) {
		return this.applyQuaternion( _quaternion.setFromEuler( euler ) );
	}
	applyAxisAngle( axis, angle ) {
		return this.applyQuaternion( _quaternion.setFromAxisAngle( axis, angle ) );
	}
	applyMatrix3( m ) {
		const x = this.x, y = this.y, z = this.z;
		const e = m.elements;
		this.x = e[ 0 ] * x + e[ 3 ] * y + e[ 6 ] * z;
		this.y = e[ 1 ] * x + e[ 4 ] * y + e[ 7 ] * z;
		this.z = e[ 2 ] * x + e[ 5 ] * y + e[ 8 ] * z;
		return this;
	}
	applyNormalMatrix( m ) {
		return this.applyMatrix3( m ).normalize();
	}
	applyMatrix4( m ) {
		const x = this.x, y = this.y, z = this.z;
		const e = m.elements;
		const w = 1 / ( e[ 3 ] * x + e[ 7 ] * y + e[ 11 ] * z + e[ 15 ] );
		this.x = ( e[ 0 ] * x + e[ 4 ] * y + e[ 8 ] * z + e[ 12 ] ) * w;
		this.y = ( e[ 1 ] * x + e[ 5 ] * y + e[ 9 ] * z + e[ 13 ] ) * w;
		this.z = ( e[ 2 ] * x + e[ 6 ] * y + e[ 10 ] * z + e[ 14 ] ) * w;
		return this;
	}
	applyQuaternion( q ) {
		const vx = this.x, vy = this.y, vz = this.z;
		const qx = q.x, qy = q.y, qz = q.z, qw = q.w;
		const tx = 2 * ( qy * vz - qz * vy );
		const ty = 2 * ( qz * vx - qx * vz );
		const tz = 2 * ( qx * vy - qy * vx );
		this.x = vx + qw * tx + qy * tz - qz * ty;
		this.y = vy + qw * ty + qz * tx - qx * tz;
		this.z = vz + qw * tz + qx * ty - qy * tx;
		return this;
	}
	project( camera ) {
		return this.applyMatrix4( camera.matrixWorldInverse ).applyMatrix4( camera.projectionMatrix );
	}
	unproject( camera ) {
		return this.applyMatrix4( camera.projectionMatrixInverse ).applyMatrix4( camera.matrixWorld );
	}
	transformDirection( m ) {
		const x = this.x, y = this.y, z = this.z;
		const e = m.elements;
		this.x = e[ 0 ] * x + e[ 4 ] * y + e[ 8 ] * z;
		this.y = e[ 1 ] * x + e[ 5 ] * y + e[ 9 ] * z;
		this.z = e[ 2 ] * x + e[ 6 ] * y + e[ 10 ] * z;
		return this.normalize();
	}
	divide( v ) {
		this.x /= v.x;
		this.y /= v.y;
		this.z /= v.z;
		return this;
	}
	divideScalar( scalar ) {
		return this.multiplyScalar( 1 / scalar );
	}
	min( v ) {
		this.x = Math.min( this.x, v.x );
		this.y = Math.min( this.y, v.y );
		this.z = Math.min( this.z, v.z );
		return this;
	}
	max( v ) {
		this.x = Math.max( this.x, v.x );
		this.y = Math.max( this.y, v.y );
		this.z = Math.max( this.z, v.z );
		return this;
	}
	clamp( min, max ) {
		this.x = clamp( this.x, min.x, max.x );
		this.y = clamp( this.y, min.y, max.y );
		this.z = clamp( this.z, min.z, max.z );
		return this;
	}
	clampScalar( minVal, maxVal ) {
		this.x = clamp( this.x, minVal, maxVal );
		this.y = clamp( this.y, minVal, maxVal );
		this.z = clamp( this.z, minVal, maxVal );
		return this;
	}
	clampLength( min, max ) {
		const length = this.length();
		return this.divideScalar( length || 1 ).multiplyScalar( clamp( length, min, max ) );
	}
	floor() {
		this.x = Math.floor( this.x );
		this.y = Math.floor( this.y );
		this.z = Math.floor( this.z );
		return this;
	}
	ceil() {
		this.x = Math.ceil( this.x );
		this.y = Math.ceil( this.y );
		this.z = Math.ceil( this.z );
		return this;
	}
	round() {
		this.x = Math.round( this.x );
		this.y = Math.round( this.y );
		this.z = Math.round( this.z );
		return this;
	}
	roundToZero() {
		this.x = Math.trunc( this.x );
		this.y = Math.trunc( this.y );
		this.z = Math.trunc( this.z );
		return this;
	}
	negate() {
		this.x = - this.x;
		this.y = - this.y;
		this.z = - this.z;
		return this;
	}
	dot( v ) {
		return this.x * v.x + this.y * v.y + this.z * v.z;
	}
	lengthSq() {
		return this.x * this.x + this.y * this.y + this.z * this.z;
	}
	length() {
		return Math.sqrt( this.x * this.x + this.y * this.y + this.z * this.z );
	}
	manhattanLength() {
		return Math.abs( this.x ) + Math.abs( this.y ) + Math.abs( this.z );
	}
	normalize() {
		return this.divideScalar( this.length() || 1 );
	}
	setLength( length ) {
		return this.normalize().multiplyScalar( length );
	}
	lerp( v, alpha ) {
		this.x += ( v.x - this.x ) * alpha;
		this.y += ( v.y - this.y ) * alpha;
		this.z += ( v.z - this.z ) * alpha;
		return this;
	}
	lerpVectors( v1, v2, alpha ) {
		this.x = v1.x + ( v2.x - v1.x ) * alpha;
		this.y = v1.y + ( v2.y - v1.y ) * alpha;
		this.z = v1.z + ( v2.z - v1.z ) * alpha;
		return this;
	}
	cross( v ) {
		return this.crossVectors( this, v );
	}
	crossVectors( a, b ) {
		const ax = a.x, ay = a.y, az = a.z;
		const bx = b.x, by = b.y, bz = b.z;
		this.x = ay * bz - az * by;
		this.y = az * bx - ax * bz;
		this.z = ax * by - ay * bx;
		return this;
	}
	projectOnVector( v ) {
		const denominator = v.lengthSq();
		if ( denominator === 0 ) return this.set( 0, 0, 0 );
		const scalar = v.dot( this ) / denominator;
		return this.copy( v ).multiplyScalar( scalar );
	}
	projectOnPlane( planeNormal ) {
		_vector.copy( this ).projectOnVector( planeNormal );
		return this.sub( _vector );
	}
	reflect( normal ) {
		return this.sub( _vector.copy( normal ).multiplyScalar( 2 * this.dot( normal ) ) );
	}
	angleTo( v ) {
		const denominator = Math.sqrt( this.lengthSq() * v.lengthSq() );
		if ( denominator === 0 ) return Math.PI / 2;
		const theta = this.dot( v ) / denominator;
		return Math.acos( clamp( theta, - 1, 1 ) );
	}
	distanceTo( v ) {
		return Math.sqrt( this.distanceToSquared( v ) );
	}
	distanceToSquared( v ) {
		const dx = this.x - v.x, dy = this.y - v.y, dz = this.z - v.z;
		return dx * dx + dy * dy + dz * dz;
	}
	manhattanDistanceTo( v ) {
		return Math.abs( this.x - v.x ) + Math.abs( this.y - v.y ) + Math.abs( this.z - v.z );
	}
	setFromSpherical( s ) {
		return this.setFromSphericalCoords( s.radius, s.phi, s.theta );
	}
	setFromSphericalCoords( radius, phi, theta ) {
		const sinPhiRadius = Math.sin( phi ) * radius;
		this.x = sinPhiRadius * Math.sin( theta );
		this.y = Math.cos( phi ) * radius;
		this.z = sinPhiRadius * Math.cos( theta );
		return this;
	}
	setFromCylindrical( c ) {
		return this.setFromCylindricalCoords( c.radius, c.theta, c.y );
	}
	setFromCylindricalCoords( radius, theta, y ) {
		this.x = radius * Math.sin( theta );
		this.y = y;
		this.z = radius * Math.cos( theta );
		return this;
	}
	setFromMatrixPosition( m ) {
		const e = m.elements;
		this.x = e[ 12 ];
		this.y = e[ 13 ];
		this.z = e[ 14 ];
		return this;
	}
	setFromMatrixScale( m ) {
		const sx = this.setFromMatrixColumn( m, 0 ).length();
		const sy = this.setFromMatrixColumn( m, 1 ).length();
		const sz = this.setFromMatrixColumn( m, 2 ).length();
		this.x = sx;
		this.y = sy;
		this.z = sz;
		return this;
	}
	setFromMatrixColumn( m, index ) {
		return this.fromArray( m.elements, index * 4 );
	}
	setFromMatrix3Column( m, index ) {
		return this.fromArray( m.elements, index * 3 );
	}
	setFromEuler( e ) {
		this.x = e._x;
		this.y = e._y;
		this.z = e._z;
		return this;
	}
	setFromColor( c ) {
		this.x = c.r;
		this.y = c.g;
		this.z = c.b;
		return this;
	}
	equals( v ) {
		return ( ( v.x === this.x ) && ( v.y === this.y ) && ( v.z === this.z ) );
	}
	fromArray( array, offset = 0 ) {
		this.x = array[ offset ];
		this.y = array[ offset + 1 ];
		this.z = array[ offset + 2 ];
		return this;
	}
	toArray( array = [], offset = 0 ) {
		array[ offset ] = this.x;
		array[ offset + 1 ] = this.y;
		array[ offset + 2 ] = this.z;
		return array;
	}
	fromBufferAttribute( attribute, index ) {
		this.x = attribute.getX( index );
		this.y = attribute.getY( index );
		this.z = attribute.getZ( index );
		return this;
	}
	random() {
		this.x = Math.random();
		this.y = Math.random();
		this.z = Math.random();
		return this;
	}
	randomDirection() {
		const theta = Math.random() * Math.PI * 2;
		const u = Math.random() * 2 - 1;
		const c = Math.sqrt( 1 - u * u );
		this.x = c * Math.cos( theta );
		this.y = u;
		this.z = c * Math.sin( theta );
		return this;
	}
	*[ Symbol.iterator ]() {
		yield this.x;
		yield this.y;
		yield this.z;
	}
}
const _vector =  new Vector3();
const _quaternion =  new Quaternion();

// Enemy behaviour. The host provides query, readTransforms, writeTransforms, getTransform, setTransform.
const STATES = {
	idle: { speed: 0, turn: 0.2, next: ( e ) => ( e.age > 1 ? 'wander' : 'idle' ) },
	wander: { speed: 1.5, turn: 0.8, next: ( e ) => ( e.distance < 12 ? 'chase' : e.age > 4 ? 'idle' : 'wander' ) },
	chase: { speed: 3.5, turn: 2.5, next: ( e ) => ( e.distance < 2 ? 'attack' : e.distance > 18 ? 'wander' : 'chase' ) },
	attack: { speed: 0, turn: 4, next: ( e ) => ( e.distance > 3 ? 'chase' : 'attack' ) },
};
const UP = new Vector3( 0, 1, 0 );
const target = new Vector3();
const position = new Vector3();
const forward = new Vector3();
const toTarget = new Vector3();
const rotation = new Quaternion();
const wanted = new Quaternion();
const enemies = new Map();
let time = 0;

class Enemy {

	constructor( seed ) {

		this.seed = seed;
		this.state = 'idle';
		this.age = seededRandom( seed ) * 2;
		this.distance = Infinity;

	}

	think( dt ) {

		this.age += dt;
		const next = STATES[ this.state ].next( this );
		if ( next !== this.state ) {

			this.state = next;
			this.age = 0;

		}

	}

	// Turns towards the player and walks, using the shared position and rotation.
	move( dt ) {

		const { speed, turn } = STATES[ this.state ];
		toTarget.subVectors( target, position );
		this.distance = toTarget.length();
		const angle = this.state === 'wander'
			? Math.sin( time * 0.3 + this.seed ) * Math.PI
			: Math.atan2( toTarget.x, toTarget.z );
		wanted.setFromAxisAngle( UP, angle );
		rotation.rotateTowards( wanted, turn * dt );
		forward.set( 0, 0, 1 ).applyQuaternion( rotation );
		position.addScaledVector( forward, speed * dt );
		position.y = damp( position.y, 0, 4, dt );

	}

}

function enemyFor( id ) {

	let enemy = enemies.get( id );
	if ( enemy === undefined ) {

		enemy = new Enemy( Number( id & 0xffffn ) + 1 );
		enemies.set( id, enemy );

	}
	return enemy;

}

function advance( dt ) {

	time += dt;
	target.set( Math.cos( time * 0.2 ) * 20, 0, Math.sin( time * 0.2 ) * 20 );

}

// One host call each way for all entities.
globalThis.tickBulk = function ( dt ) {

	advance( dt );
	const ids = query();
	const t = readTransforms( ids );
	for ( let i = 0; i < ids.length; i ++ ) {

		const o = i * 10;
		const enemy = enemyFor( ids[ i ] );
		position.set( t[ o ], t[ o + 1 ], t[ o + 2 ] );
		rotation.set( t[ o + 3 ], t[ o + 4 ], t[ o + 5 ], t[ o + 6 ] );
		enemy.think( dt );
		enemy.move( dt );
		t[ o ] = position.x;
		t[ o + 1 ] = position.y;
		t[ o + 2 ] = position.z;
		t[ o + 3 ] = rotation.x;
		t[ o + 4 ] = rotation.y;
		t[ o + 5 ] = rotation.z;
		t[ o + 6 ] = rotation.w;

	}
	writeTransforms( ids, t );

};

// Two host calls per entity, with objects.
globalThis.tickEach = function ( dt ) {

	advance( dt );
	for ( const id of query() ) {

		const t = getTransform( id );
		const enemy = enemyFor( id );
		position.copy( t.translation );
		rotation.set( t.rotation.x, t.rotation.y, t.rotation.z, t.rotation.w );
		enemy.think( dt );
		enemy.move( dt );
		t.translation.x = position.x;
		t.translation.y = position.y;
		t.translation.z = position.z;
		t.rotation.x = rotation.x;
		t.rotation.y = rotation.y;
		t.rotation.z = rotation.z;
		t.rotation.w = rotation.w;
		setTransform( id, t );

	}

};
