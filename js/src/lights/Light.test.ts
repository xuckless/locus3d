// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/lights/Light.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Light } from './Light.ts';

import { Object3D } from '../core/Object3D.ts';
import { runStdLightTests } from '../../../tests/math/qunit-light-utils.ts';

export default QUnit.module( 'Lights', () => {

	QUnit.module( 'Light', ( hooks ) => {

		let lights = undefined;
		hooks.beforeEach( function () {

			const parameters = {
				color: 0xaaaaaa,
				intensity: 0.5
			};

			lights = [
				new Light(),
				new Light( parameters.color ),
				new Light( parameters.color, parameters.intensity )
			];

		} );

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new Light();
			assert.strictEqual(
				object instanceof Object3D, true,
				'Light extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new Light();
			assert.ok( object, 'Can instantiate a Light.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new Light();
			assert.ok(
				object.type === 'Light',
				'Light.type should be Light'
			);

		} );

		// PUBLIC
		QUnit.test( 'isLight', ( assert ) => {

			const object = new Light();
			assert.ok(
				object.isLight,
				'Light.isLight should be true'
			);

		} );

		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			// empty, test exists
			const object = new Light();
			object.dispose();

		} );

		// OTHERS
		QUnit.test( 'Standard light tests', ( assert ) => {

			runStdLightTests( assert, lights );

		} );

	} );

} );
