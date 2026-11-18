// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/DataTextureLoader.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { DataTextureLoader } from './DataTextureLoader.ts';

import { Loader } from './Loader.ts';

export default QUnit.module( 'Loaders', () => {

	QUnit.module( 'DataTextureLoader', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new DataTextureLoader();
			assert.strictEqual(
				object instanceof Loader, true,
				'DataTextureLoader extends from Loader'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new DataTextureLoader();
			assert.ok( object, 'Can instantiate a DataTextureLoader.' );

		} );

	} );

} );
