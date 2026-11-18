// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/AxesHelper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { AxesHelper } from './AxesHelper.ts';

import { LineSegments } from '../objects/LineSegments.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'AxesHelper', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new AxesHelper();
			assert.strictEqual(
				object instanceof LineSegments, true,
				'AxesHelper extends from LineSegments'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new AxesHelper();
			assert.ok( object, 'Can instantiate an AxesHelper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new AxesHelper();
			assert.ok(
				object.type === 'AxesHelper',
				'AxesHelper.type should be AxesHelper'
			);

		} );

		// PUBLIC

		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const object = new AxesHelper();
			object.dispose();

		} );

	} );

} );
