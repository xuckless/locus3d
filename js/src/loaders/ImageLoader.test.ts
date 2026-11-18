// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/ImageLoader.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { ImageLoader } from './ImageLoader.ts';

import { Loader } from './Loader.ts';
import { installFakeDom, uninstallFakeDom } from '../../../tests/math/fake-dom.ts';

export default QUnit.module( 'Loaders', () => {

	// Adapted: three runs this in a browser; here `document.createElementNS( 'img' )` is the fake loading image from tests/math/fake-dom.ts.
	QUnit.module( 'ImageLoader', ( hooks ) => {

		hooks.before( installFakeDom );
		hooks.after( uninstallFakeDom );

		QUnit.test( 'image request priority', async ( assert ) => {

			const image = await new ImageLoader().setPriority( 'high' ).loadAsync( '/examples/textures/uv_grid_opengl.jpg' );
			assert.strictEqual( image.fetchPriority, 'high' );

		} );

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new ImageLoader();
			assert.strictEqual(
				object instanceof Loader, true,
				'ImageLoader extends from Loader'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new ImageLoader();
			assert.ok( object, 'Can instantiate an ImageLoader.' );

		} );

	} );

} );
