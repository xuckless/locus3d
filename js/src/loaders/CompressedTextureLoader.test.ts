// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/CompressedTextureLoader.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { CompressedTextureLoader } from './CompressedTextureLoader.ts';

import { Loader } from './Loader.ts';

export default QUnit.module( 'Loaders', () => {

	QUnit.module( 'CompressedTextureLoader', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new CompressedTextureLoader();
			assert.strictEqual(
				object instanceof Loader, true,
				'CompressedTextureLoader extends from Loader'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new CompressedTextureLoader();
			assert.ok( object, 'Can instantiate a CompressedTextureLoader.' );

		} );

	} );

} );
