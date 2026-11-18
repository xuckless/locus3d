// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/DepthTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { DepthTexture } from './DepthTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'DepthTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new DepthTexture();
			assert.strictEqual(
				object instanceof Texture, true,
				'DepthTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new DepthTexture();
			assert.ok( object, 'Can instantiate a DepthTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isDepthTexture', ( assert ) => {

			const object = new DepthTexture();
			assert.ok(
				object.isDepthTexture,
				'DepthTexture.isDepthTexture should be true'
			);

		} );

	} );

} );
