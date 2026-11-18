// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/CompressedTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { CompressedTexture } from './CompressedTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'CompressedTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new CompressedTexture();
			assert.strictEqual(
				object instanceof Texture, true,
				'CompressedTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new CompressedTexture();
			assert.ok( object, 'Can instantiate a CompressedTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isCompressedTexture', ( assert ) => {

			const object = new CompressedTexture();
			assert.ok(
				object.isCompressedTexture,
				'CompressedTexture.isCompressedTexture should be true'
			);

		} );

	} );

} );
