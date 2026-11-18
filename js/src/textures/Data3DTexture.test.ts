// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/Data3DTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Data3DTexture } from './Data3DTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'Data3DTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new Data3DTexture();
			assert.strictEqual(
				object instanceof Texture, true,
				'Data3DTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new Data3DTexture();
			assert.ok( object, 'Can instantiate a Data3DTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isData3DTexture', ( assert ) => {

			const object = new Data3DTexture();
			assert.ok(
				object.isData3DTexture,
				'Data3DTexture.isData3DTexture should be true'
			);

		} );

	} );

} );
