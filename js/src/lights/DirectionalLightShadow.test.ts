// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/lights/DirectionalLightShadow.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { DirectionalLightShadow } from './DirectionalLightShadow.ts';

import { LightShadow } from './LightShadow.ts';
import { ObjectLoader } from '../loaders/ObjectLoader.ts';
import { DirectionalLight } from './DirectionalLight.ts';

export default QUnit.module( 'Lights', () => {

	QUnit.module( 'DirectionalLightShadow', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new DirectionalLightShadow();
			assert.strictEqual(
				object instanceof LightShadow, true,
				'DirectionalLightShadow extends from LightShadow'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new DirectionalLightShadow();
			assert.ok( object, 'Can instantiate a DirectionalLightShadow.' );

		} );

		// PUBLIC
		QUnit.test( 'isDirectionalLightShadow', ( assert ) => {

			const object = new DirectionalLightShadow();
			assert.ok(
				object.isDirectionalLightShadow,
				'DirectionalLightShadow.isDirectionalLightShadow should be true'
			);

		} );

		// OTHERS
		QUnit.test( 'clone/copy', ( assert ) => {

			const a = new DirectionalLightShadow();
			const b = new DirectionalLightShadow();

			assert.notDeepEqual( a, b, 'Newly instanced shadows are not equal' );

			const c = a.clone();
			assert.smartEqual( a, c, 'Shadows are identical after clone()' );

			c.mapSize.set( 1024, 1024 );
			assert.notDeepEqual( a, c, 'Shadows are different again after change' );

			b.copy( a );
			assert.smartEqual( a, b, 'Shadows are identical after copy()' );

			b.mapSize.set( 512, 512 );
			assert.notDeepEqual( a, b, 'Shadows are different again after change' );

		} );

		QUnit.test( 'toJSON', ( assert ) => {

			const light = new DirectionalLight();
			const shadow = new DirectionalLightShadow();

			shadow.bias = 10;
			shadow.radius = 5;
			shadow.mapSize.set( 1024, 1024 );
			light.shadow = shadow;

			const json = light.toJSON();
			const newLight = new ObjectLoader().parse( json );

			assert.smartEqual(
				newLight.shadow, light.shadow,
				'Reloaded shadow is identical to the original one'
			);

		} );

	} );

} );
