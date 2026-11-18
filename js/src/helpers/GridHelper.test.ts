// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/GridHelper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { GridHelper } from './GridHelper.ts';

import { LineSegments } from '../objects/LineSegments.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'GridHelper', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new GridHelper();
			assert.strictEqual(
				object instanceof LineSegments, true,
				'GridHelper extends from LineSegments'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new GridHelper();
			assert.ok( object, 'Can instantiate a GridHelper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new GridHelper();
			assert.ok(
				object.type === 'GridHelper',
				'GridHelper.type should be GridHelper'
			);

		} );

		// PUBLIC
		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const object = new GridHelper();
			object.dispose();

		} );

	} );

} );
