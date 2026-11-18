// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/animation/tracks/BooleanKeyframeTrack.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { BooleanKeyframeTrack } from './BooleanKeyframeTrack.ts';

import { KeyframeTrack } from '../KeyframeTrack.ts';

export default QUnit.module( 'Animation', () => {

	QUnit.module( 'Tracks', () => {

		QUnit.module( 'BooleanKeyframeTrack', () => {

			const parameters = {
				name: '.visible',
				times: [ 0, 1 ],
				values: [ true, false ],
			};

			// INHERITANCE
			QUnit.test( 'Extending', ( assert ) => {

				const object = new BooleanKeyframeTrack( parameters.name, parameters.times, parameters.values );
				assert.strictEqual(
					object instanceof KeyframeTrack, true,
					'BooleanKeyframeTrack extends from KeyframeTrack'
				);

			} );

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				// name, times, values
				const object = new BooleanKeyframeTrack( parameters.name, parameters.times, parameters.values );
				assert.ok( object, 'Can instantiate a BooleanKeyframeTrack.' );

			} );

		} );

	} );

} );
