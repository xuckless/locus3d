// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/DirectionalLightHelper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { DirectionalLightHelper } from './DirectionalLightHelper.ts';

import { Object3D } from '../core/Object3D.ts';
import { DirectionalLight } from '../lights/DirectionalLight.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'DirectionalLightHelper', () => {

		const parameters = {
			size: 1,
			color: 0xaaaaaa,
			intensity: 0.8
		};

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const light = new DirectionalLight( parameters.color );
			const object = new DirectionalLightHelper( light, parameters.size, parameters.color );
			assert.strictEqual(
				object instanceof Object3D, true,
				'DirectionalLightHelper extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const light = new DirectionalLight( parameters.color );
			const object = new DirectionalLightHelper( light, parameters.size, parameters.color );
			assert.ok( object, 'Can instantiate a DirectionalLightHelper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const light = new DirectionalLight( parameters.color );
			const object = new DirectionalLightHelper( light, parameters.size, parameters.color );
			assert.ok(
				object.type === 'DirectionalLightHelper',
				'DirectionalLightHelper.type should be DirectionalLightHelper'
			);

		} );

		// PUBLIC
		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const light = new DirectionalLight( parameters.color );
			const object = new DirectionalLightHelper( light, parameters.size, parameters.color );
			object.dispose();

		} );

	} );

} );
