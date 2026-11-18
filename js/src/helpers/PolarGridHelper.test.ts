// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/PolarGridHelper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { PolarGridHelper } from './PolarGridHelper.ts';

import { LineSegments } from '../objects/LineSegments.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'PolarGridHelper', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new PolarGridHelper();
			assert.strictEqual(
				object instanceof LineSegments, true,
				'PolarGridHelper extends from LineSegments'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new PolarGridHelper();
			assert.ok( object, 'Can instantiate a PolarGridHelper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new PolarGridHelper();
			assert.ok(
				object.type === 'PolarGridHelper',
				'PolarGridHelper.type should be PolarGridHelper'
			);

		} );

		// PUBLIC
		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const object = new PolarGridHelper();
			object.dispose();

		} );

	} );

} );
