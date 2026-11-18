// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/scenes/Fog.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Fog } from './Fog.ts';

export default QUnit.module( 'Scenes', () => {

	QUnit.module( 'Fog', () => {

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			// Fog( color, near = 1, far = 1000 )

			// no params
			const object = new Fog();
			assert.ok( object, 'Can instantiate a Fog.' );

			// color
			const object_color = new Fog( 0xffffff );
			assert.ok( object_color, 'Can instantiate a Fog with color.' );

			// color, near, far
			const object_all = new Fog( 0xffffff, 0.015, 100 );
			assert.ok( object_all, 'Can instantiate a Fog with color, near, far.' );

		} );

		// PUBLIC
		QUnit.test( 'isFog', ( assert ) => {

			const object = new Fog();
			assert.ok(
				object.isFog,
				'Fog.isFog should be true'
			);

		} );

	} );

} );
