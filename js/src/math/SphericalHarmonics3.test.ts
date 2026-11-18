// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/math/SphericalHarmonics3.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { SphericalHarmonics3 } from './SphericalHarmonics3.ts';

export default QUnit.module( 'Maths', () => {

	QUnit.module( 'SphericalHarmonics3', () => {

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new SphericalHarmonics3();
			assert.ok( object, 'Can instantiate a SphericalHarmonics3.' );

		} );

		// PUBLIC
		QUnit.test( 'isSphericalHarmonics3', ( assert ) => {

			const object = new SphericalHarmonics3();
			assert.ok(
				object.isSphericalHarmonics3,
				'SphericalHarmonics3.isSphericalHarmonics3 should be true'
			);

		} );

		// PUBLIC - STATIC

	} );

} );
