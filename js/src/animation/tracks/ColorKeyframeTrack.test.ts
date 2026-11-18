// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/animation/tracks/ColorKeyframeTrack.tests.js
import { QUnit } from '../../../../tests/math/qunit-shim.ts';
import { ColorKeyframeTrack } from './ColorKeyframeTrack.ts';

import { KeyframeTrack } from '../KeyframeTrack.ts';

export default QUnit.module( 'Animation', () => {

	QUnit.module( 'Tracks', () => {

		QUnit.module( 'ColorKeyframeTrack', () => {

			const parameters = {
				name: '.material.diffuse',
				times: [ 0, 1 ],
				values: [ 0, 0.5, 1.0 ],
				interpolation: ColorKeyframeTrack.DefaultInterpolation
			};

			// INHERITANCE
			QUnit.test( 'Extending', ( assert ) => {

				const object = new ColorKeyframeTrack( parameters.name, parameters.times, parameters.values );
				assert.strictEqual(
					object instanceof KeyframeTrack, true,
					'ColorKeyframeTrack extends from KeyframeTrack'
				);

			} );

			// INSTANCING
			QUnit.test( 'Instancing', ( assert ) => {

				// name, times, values
				const object = new ColorKeyframeTrack( parameters.name, parameters.times, parameters.values );
				assert.ok( object, 'Can instantiate a ColorKeyframeTrack.' );

				// name, times, values, interpolation
				const object_all = new ColorKeyframeTrack( parameters.name, parameters.times, parameters.values, parameters.interpolation );
				assert.ok( object_all, 'Can instantiate a ColorKeyframeTrack with name, times, values, interpolation.' );

			} );

		} );

	} );

} );
