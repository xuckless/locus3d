// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/animation/tracks/StringKeyframeTrack.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { StringKeyframeTrack } from './StringKeyframeTrack.ts';

import { KeyframeTrack } from '../KeyframeTrack.ts';

export default QUnit.module( 'Animation', () => {

	QUnit.module( 'Tracks', () => {

		QUnit.module( 'StringKeyframeTrack', () => {

			const parameters = {
				name: '.name',
				times: [ 0, 1 ],
				values: [ 'foo', 'bar' ],
			};

			// INHERITANCE
			QUnit.test( 'Extending', ( assert ) => {

				const object = new StringKeyframeTrack( parameters.name, parameters.times, parameters.values );
				assert.strictEqual(
					object instanceof KeyframeTrack, true,
					'StringKeyframeTrack extends from KeyframeTrack'
				);

			} );

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				// name, times, values
				const object = new StringKeyframeTrack( parameters.name, parameters.times, parameters.values );
				assert.ok( object, 'Can instantiate a StringKeyframeTrack.' );

			} );

		} );

	} );

} );
