// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/AnimationLoader.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { AnimationLoader } from './AnimationLoader.ts';

import { Loader } from './Loader.ts';

export default QUnit.module( 'Loaders', () => {

	QUnit.module( 'AnimationLoader', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new AnimationLoader();
			assert.strictEqual(
				object instanceof Loader, true,
				'AnimationLoader extends from Loader'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new AnimationLoader();
			assert.ok( object, 'Can instantiate an AnimationLoader.' );

		} );

	} );

} );
