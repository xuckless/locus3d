// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/cameras/ArrayCamera.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { ArrayCamera } from './ArrayCamera.ts';

import { PerspectiveCamera } from './PerspectiveCamera.ts';

export default QUnit.module( 'Cameras', () => {

	QUnit.module( 'ArrayCamera', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new ArrayCamera();
			assert.strictEqual(
				object instanceof PerspectiveCamera, true,
				'ArrayCamera extends from PerspectiveCamera'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new ArrayCamera();
			assert.ok( object, 'Can instantiate an ArrayCamera.' );

		} );

		// PUBLIC
		QUnit.test( 'isArrayCamera', ( assert ) => {

			const object = new ArrayCamera();
			assert.ok(
				object.isArrayCamera,
				'ArrayCamera.isArrayCamera should be true'
			);

		} );

	} );

} );
