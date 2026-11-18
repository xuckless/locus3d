// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/helpers/SpotLightHelper.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { SpotLightHelper } from './SpotLightHelper.ts';

import { Object3D } from '../core/Object3D.ts';
import { SpotLight } from '../lights/SpotLight.ts';

export default QUnit.module( 'Helpers', () => {

	QUnit.module( 'SpotLightHelper', () => {

		const parameters = {
			color: 0xaaaaaa,
			intensity: 0.5,
			distance: 100,
			angle: 0.8,
			penumbra: 8,
			decay: 2
		};

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const light = new SpotLight( parameters.color );
			const object = new SpotLightHelper( light, parameters.color );
			assert.strictEqual(
				object instanceof Object3D, true,
				'SpotLightHelper extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const light = new SpotLight( parameters.color );
			const object = new SpotLightHelper( light, parameters.color );
			assert.ok( object, 'Can instantiate a SpotLightHelper.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const light = new SpotLight( parameters.color );
			const object = new SpotLightHelper( light, parameters.color );
			assert.ok(
				object.type === 'SpotLightHelper',
				'SpotLightHelper.type should be SpotLightHelper'
			);

		} );

		// PUBLIC
		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const light = new SpotLight( parameters.color );
			const object = new SpotLightHelper( light, parameters.color );
			object.dispose();

		} );

	} );

} );
