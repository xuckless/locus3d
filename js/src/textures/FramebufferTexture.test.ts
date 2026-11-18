// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/FramebufferTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { FramebufferTexture } from './FramebufferTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'FramebufferTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new FramebufferTexture();
			assert.strictEqual(
				object instanceof Texture, true,
				'FramebufferTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new FramebufferTexture();
			assert.ok( object, 'Can instantiate a FramebufferTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isFramebufferTexture', ( assert ) => {

			const object = new FramebufferTexture();
			assert.ok(
				object.isFramebufferTexture,
				'FramebufferTexture.isFramebufferTexture should be true'
			);

		} );

	} );

} );
