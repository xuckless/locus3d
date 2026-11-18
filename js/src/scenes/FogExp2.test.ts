// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/scenes/FogExp2.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { FogExp2 } from './FogExp2.ts';

export default QUnit.module( 'Scenes', () => {

	QUnit.module( 'FoxExp2', () => {

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			// FoxExp2( color, density = 0.00025 )

			// no params
			const object = new FogExp2();
			assert.ok( object, 'Can instantiate a FogExp2.' );

			// color
			const object_color = new FogExp2( 0xffffff );
			assert.ok( object_color, 'Can instantiate a FogExp2 with color.' );

			// color, density
			const object_all = new FogExp2( 0xffffff, 0.00030 );
			assert.ok( object_all, 'Can instantiate a FogExp2 with color, density.' );

		} );

		// PUBLIC STUFF
		QUnit.test( 'isFogExp2', ( assert ) => {

			const object = new FogExp2();
			assert.ok(
				object.isFogExp2,
				'FogExp2.isFogExp2 should be true'
			);

		} );

	} );

} );
