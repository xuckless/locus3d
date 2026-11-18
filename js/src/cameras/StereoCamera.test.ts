// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/cameras/StereoCamera.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { StereoCamera } from './StereoCamera.ts';

export default QUnit.module( 'Cameras', () => {

	QUnit.module( 'StereoCamera', () => {

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new StereoCamera();
			assert.ok( object, 'Can instantiate a StereoCamera.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new StereoCamera();
			assert.ok(
				object.type === 'StereoCamera',
				'StereoCamera.type should be StereoCamera'
			);

		} );

	} );

} );
