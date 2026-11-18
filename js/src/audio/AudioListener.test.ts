// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/audio/AudioListener.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { AudioListener } from './AudioListener.ts';

import { Object3D } from '../core/Object3D.ts';

export default QUnit.module( 'Audios', () => {

	QUnit.module( 'AudioListener', ( hooks ) => {

		function mockWindowAudioContext() {

			global.window = {
				AudioContext: function () {

					return {
						createGain: () => {

							return {
								connect: () => {},
							};

						}
					};

				},
			};

		}

		if ( typeof window === 'undefined' ) {

			hooks.before( function () {

				mockWindowAudioContext();

			} );

			hooks.after( function () {

				global.window = undefined;

			} );

		}

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new AudioListener();
			assert.strictEqual(
				object instanceof Object3D, true,
				'AudioListener extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new AudioListener();
			assert.ok( object, 'Can instantiate an AudioListener.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new AudioListener();
			assert.ok(
				object.type === 'AudioListener',
				'AudioListener.type should be AudioListener'
			);

		} );

	} );

} );
