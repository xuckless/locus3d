// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/CanvasTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { CanvasTexture } from './CanvasTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'CanvasTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new CanvasTexture();
			assert.strictEqual(
				object instanceof Texture, true,
				'CanvasTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new CanvasTexture();
			assert.ok( object, 'Can instantiate a CanvasTexture.' );

		} );

		// PUBLIC
		QUnit.test( 'isCanvasTexture', ( assert ) => {

			const object = new CanvasTexture();
			assert.ok(
				object.isCanvasTexture,
				'CanvasTexture.isCanvasTexture should be true'
			);

		} );

	} );

} );
