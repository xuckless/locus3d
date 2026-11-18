// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/extras/core/Path.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { Path } from './Path.ts';

import { CurvePath } from './CurvePath.ts';

export default QUnit.module( 'Extras', () => {

	QUnit.module( 'Core', () => {

		QUnit.module( 'Path', () => {

			// INHERITANCE
			QUnit.test( 'Extending', ( assert ) => {

				const object = new Path();
				assert.strictEqual(
					object instanceof CurvePath, true,
					'Path extends from CurvePath'
				);

			} );

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				const object = new Path();
				assert.ok( object, 'Can instantiate a Path.' );

			} );

			// PROPERTIES
			QUnit.test( 'type', ( assert ) => {

				const object = new Path();
				assert.ok(
					object.type === 'Path',
					'Path.type should be Path'
				);

			} );

		} );

	} );

} );
