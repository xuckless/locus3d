// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/CubeTextureLoader.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { CubeTextureLoader } from './CubeTextureLoader.ts';

import { Loader } from './Loader.ts';

export default QUnit.module( 'Loaders', () => {

	QUnit.module( 'CubeTextureLoader', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new CubeTextureLoader();
			assert.strictEqual(
				object instanceof Loader, true,
				'CubeTextureLoader extends from Loader'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new CubeTextureLoader();
			assert.ok( object, 'Can instantiate a CubeTextureLoader.' );

		} );

	} );

} );
