// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/math/interpolants/QuaternionLinearInterpolant.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { QuaternionLinearInterpolant } from './QuaternionLinearInterpolant.ts';

import { Interpolant } from '../Interpolant.ts';

export default QUnit.module( 'Maths', () => {

	QUnit.module( 'Interpolants', () => {

		QUnit.module( 'QuaternionLinearInterpolant', () => {

			// INHERITANCE
			QUnit.test( 'Extending', ( assert ) => {

				const object = new QuaternionLinearInterpolant( null, [ 1, 11, 2, 22, 3, 33 ], 2, [] );
				assert.strictEqual(
					object instanceof Interpolant, true,
					'QuaternionLinearInterpolant extends from Interpolant'
				);

			} );

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				// parameterPositions, sampleValues, sampleSize, resultBuffer
				const object = new QuaternionLinearInterpolant( null, [ 1, 11, 2, 22, 3, 33 ], 2, [] );
				assert.ok( object, 'Can instantiate a QuaternionLinearInterpolant.' );

			} );

			// PRIVATE - TEMPLATE METHODS

		} );

	} );

} );
