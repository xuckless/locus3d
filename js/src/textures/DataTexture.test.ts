// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/DataTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { DataTexture } from './DataTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'DataTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new DataTexture();
			assert.strictEqual(
				object instanceof Texture, true,
				'DataTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new DataTexture();
			assert.ok( object, 'Can instantiate a DataTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isDataTexture', ( assert ) => {

			const object = new DataTexture();
			assert.ok(
				object.isDataTexture,
				'DataTexture.isDataTexture should be true'
			);

		} );

	} );

} );
