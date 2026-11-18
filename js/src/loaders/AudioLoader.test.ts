// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/AudioLoader.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { AudioLoader } from './AudioLoader.ts';

import { Loader } from './Loader.ts';

export default QUnit.module( 'Loaders', () => {

	QUnit.module( 'AudioLoader', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new AudioLoader();
			assert.strictEqual(
				object instanceof Loader, true,
				'AudioLoader extends from Loader'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new AudioLoader();
			assert.ok( object, 'Can instantiate an AudioLoader.' );

		} );

	} );

} );
