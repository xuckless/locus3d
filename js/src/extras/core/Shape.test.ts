// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/extras/core/Shape.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { Shape } from './Shape.ts';

import { Path } from './Path.ts';

export default QUnit.module( 'Extras', () => {

	QUnit.module( 'Core', () => {

		QUnit.module( 'Shape', () => {

			// INHERITANCE
			QUnit.test( 'Extending', ( assert ) => {

				const object = new Shape();
				assert.strictEqual(
					object instanceof Path, true,
					'Shape extends from Path'
				);

			} );

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				const object = new Shape();
				assert.ok( object, 'Can instantiate a Shape.' );

			} );

			// PROPERTIES
			QUnit.test( 'type', ( assert ) => {

				const object = new Shape();
				assert.ok(
					object.type === 'Shape',
					'Shape.type should be Shape'
				);

			} );

		} );

	} );

} );
