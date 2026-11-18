// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/DataArrayTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { DataArrayTexture } from './DataArrayTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'DataArrayTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new DataArrayTexture();
			assert.strictEqual(
				object instanceof Texture, true,
				'DataArrayTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new DataArrayTexture();
			assert.ok( object, 'Can instantiate a DataArrayTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isDataArrayTexture', ( assert ) => {

			const object = new DataArrayTexture();
			assert.ok(
				object.isDataArrayTexture,
				'DataArrayTexture.isDataArrayTexture should be true'
			);

		} );

	} );

} );
