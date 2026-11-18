// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/extras/core/ShapePath.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { ShapePath } from './ShapePath.ts';

export default QUnit.module( 'Extras', () => {

	QUnit.module( 'Core', () => {

		QUnit.module( 'ShapePath', () => {

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				const object = new ShapePath();
				assert.ok( object, 'Can instantiate a ShapePath.' );

			} );

			// PROPERTIES
			QUnit.test( 'type', ( assert ) => {

				const object = new ShapePath();
				assert.ok(
					object.type === 'ShapePath',
					'ShapePath.type should be ShapePath'
				);

			} );

		} );

	} );

} );
