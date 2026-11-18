// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/TextureLoader.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { TextureLoader } from './TextureLoader.ts';

import { Loader } from './Loader.ts';

export default QUnit.module( 'Loaders', () => {

	QUnit.module( 'TextureLoader', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new TextureLoader();
			assert.strictEqual(
				object instanceof Loader, true,
				'TextureLoader extends from Loader'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new TextureLoader();
			assert.ok( object, 'Can instantiate a TextureLoader.' );

		} );

	} );

} );
