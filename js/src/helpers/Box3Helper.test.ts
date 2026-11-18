// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/Box3Helper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Box3Helper } from './Box3Helper.ts';

import { LineSegments } from '../objects/LineSegments.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'Box3Helper', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new Box3Helper();
			assert.strictEqual(
				object instanceof LineSegments, true,
				'Box3Helper extends from LineSegments'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new Box3Helper();
			assert.ok( object, 'Can instantiate a Box3Helper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new Box3Helper();
			assert.ok(
				object.type === 'Box3Helper',
				'Box3Helper.type should be Box3Helper'
			);

		} );

		// PUBLIC

		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const object = new Box3Helper();
			object.dispose();

		} );

	} );

} );
