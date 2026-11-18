// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/PlaneHelper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { PlaneHelper } from './PlaneHelper.ts';

import { Line } from '../objects/Line.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'PlaneHelper', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new PlaneHelper();
			assert.strictEqual(
				object instanceof Line, true,
				'PlaneHelper extends from Line'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new PlaneHelper();
			assert.ok( object, 'Can instantiate a PlaneHelper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new PlaneHelper();
			assert.ok(
				object.type === 'PlaneHelper',
				'PlaneHelper.type should be PlaneHelper'
			);

		} );

		// PUBLIC

		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const object = new PlaneHelper();
			object.dispose();

		} );

	} );

} );
