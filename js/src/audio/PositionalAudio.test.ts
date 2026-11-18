// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/audio/PositionalAudio.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { PositionalAudio } from './PositionalAudio.ts';

import { Audio } from './Audio.ts';

export default QUnit.module( 'Audios', () => {

	QUnit.module( 'PositionalAudio', () => {

		function mock3DListener() {

			return {
				context: {
					createGain: () => {

						return {
							connect: () => {},
						};

					},
					createPanner: () => {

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

			const listener = mock3DListener();
			const object = new PositionalAudio( listener );
			assert.strictEqual(
				object instanceof Audio, true,
				'PositionalAudio extends from Audio'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const listener = mock3DListener();
			const object = new PositionalAudio( listener );
			assert.ok( object, 'Can instantiate a PositionalAudio.' );

		} );

	} );

} );
