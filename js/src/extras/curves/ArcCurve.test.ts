// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/extras/curves/ArcCurve.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { ArcCurve } from './ArcCurve.ts';

import { EllipseCurve } from './EllipseCurve.ts';

export default QUnit.module( 'Extras', () => {

	QUnit.module( 'Curves', () => {

		QUnit.module( 'ArcCurve', () => {

			// INHERITANCE
			QUnit.test( 'Extending', ( assert ) => {

				const object = new ArcCurve();
				assert.strictEqual(
					object instanceof EllipseCurve, true,
					'ArcCurve extends from EllipseCurve'
				);

			} );

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				const object = new ArcCurve();
				assert.ok( object, 'Can instantiate an ArcCurve.' );

			} );

			// PROPERTIES
			QUnit.test( 'type', ( assert ) => {

				const object = new ArcCurve();
				assert.ok(
					object.type === 'ArcCurve',
					'ArcCurve.type should be ArcCurve'
				);

			} );

			// PUBLIC
			QUnit.test( 'isArcCurve', ( assert ) => {

				const object = new ArcCurve();
				assert.ok(
					object.isArcCurve,
					'ArcCurve.isArcCurve should be true'
				);

			} );

		} );

	} );

} );
