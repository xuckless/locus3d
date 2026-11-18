// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/audio/Audio.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Audio } from './Audio.ts';

import { Object3D } from '../core/Object3D.ts';

export default QUnit.module( 'Audios', () => {

	QUnit.module( 'Audio', () => {

		function mockListener() {

			return {
				context: {
					createGain: () => {

						return {
							connect: () => {},
						};

					}
				},
				getInput: () => {},
			};

		}

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const listener = mockListener();
			const object = new Audio( listener );
			assert.strictEqual(
				object instanceof Object3D, true,
				'Audio extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const listener = mockListener();
			const object = new Audio( listener );
			assert.ok( object, 'Can instantiate an Audio.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const listener = mockListener();
			const object = new Audio( listener );
			assert.ok(
				object.type === 'Audio',
				'Audio.type should be Audio'
			);

		} );

	} );

} );
