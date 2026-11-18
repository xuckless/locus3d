// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/textures/VideoTexture.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { VideoTexture } from './VideoTexture.ts';

import { Texture } from './Texture.ts';

export default QUnit.module( 'Textures', () => {

	QUnit.module( 'VideoTexture', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const videoDocumentElement = {};
			const object = new VideoTexture( videoDocumentElement );
			assert.strictEqual(
				object instanceof Texture, true,
				'VideoTexture extends from Texture'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const videoDocumentElement = {};
			const object = new VideoTexture( videoDocumentElement );
			assert.ok( object, 'Can instantiate a VideoTexture.' );

		} );

		// PUBLIC STUFF
		QUnit.test( 'isVideoTexture', ( assert ) => {

			const videoDocumentElement = {};
			const object = new VideoTexture( videoDocumentElement );
			assert.ok(
				object.isVideoTexture,
				'VideoTexture.isVideoTexture should be true'
			);

		} );

	} );

} );
