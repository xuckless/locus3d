// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/ArrowHelper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { ArrowHelper } from './ArrowHelper.ts';

import { Object3D } from '../core/Object3D.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'ArrowHelper', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new ArrowHelper();
			assert.strictEqual(
				object instanceof Object3D, true,
				'ArrowHelper extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new ArrowHelper();
			assert.ok( object, 'Can instantiate an ArrowHelper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new ArrowHelper();
			assert.ok(
				object.type === 'ArrowHelper',
				'ArrowHelper.type should be ArrowHelper'
			);

		} );

		// PUBLIC

		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const object = new ArrowHelper();
			object.dispose();

		} );

	} );

} );
