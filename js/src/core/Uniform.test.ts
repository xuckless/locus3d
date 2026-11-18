// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/core/Uniform.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Uniform } from './Uniform.ts';
import { Vector3 } from '../math/Vector3.ts';
import {
	x,
	y,
	z
} from '../../../tests/math/qunit-shim.ts';

export default QUnit.module( 'Core', () => {

	QUnit.module( 'Uniform', () => {

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			let a;
			const b = new Vector3( x, y, z );

			a = new Uniform( 5 );
			assert.strictEqual( a.value, 5, 'New constructor works with simple values' );

			a = new Uniform( b );
			assert.ok( a.value.equals( b ), 'New constructor works with complex values' );

		} );

		// PUBLIC
		QUnit.test( 'clone', ( assert ) => {

			let a = new Uniform( 23 );
			let b = a.clone();

			assert.strictEqual( b.value, a.value, 'clone() with simple values works' );

			a = new Uniform( new Vector3( 1, 2, 3 ) );
			b = a.clone();

			assert.ok( b.value.equals( a.value ), 'clone() with complex values works' );

		} );

	} );

} );
