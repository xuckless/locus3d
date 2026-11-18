// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/CompressedArrayTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { CompressedArrayTexture } from './CompressedArrayTexture.ts';

import { CompressedTexture } from './CompressedTexture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'CompressedArrayTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new CompressedArrayTexture();
			assert.strictEqual(
				object instanceof CompressedTexture, true,
				'CompressedArrayTexture extends from CompressedTexture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new CompressedArrayTexture();
			assert.ok( object, 'Can instantiate a CompressedArrayTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isCompressedArrayTexture', ( assert ) => {

			const object = new CompressedArrayTexture();
			assert.ok(
				object.isCompressedArrayTexture,
				'CompressedArrayTexture.isCompressedArrayTexture should be true'
			);

		} );

	} );

} );
