// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/lights/AmbientLight.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { AmbientLight } from './AmbientLight.ts';

import { Light } from './Light.ts';
import { runStdLightTests } from '../../../tests/math/qunit-light-utils.ts';

export default QUnit.module( 'Lights', () => {

	QUnit.module( 'AmbientLight', ( hooks ) => {

		let lights = undefined;
		hooks.beforeEach( function () {

			const parameters = {
				color: 0xaaaaaa,
				intensity: 0.5
			};

			lights = [
				new AmbientLight(),
				new AmbientLight( parameters.color ),
				new AmbientLight( parameters.color, parameters.intensity )
			];

		} );

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new AmbientLight();
			assert.strictEqual(
				object instanceof Light, true,
				'AmbientLight extends from Light'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new AmbientLight();
			assert.ok( object, 'Can instantiate an AmbientLight.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new AmbientLight();
			assert.ok(
				object.type === 'AmbientLight',
				'AmbientLight.type should be AmbientLight'
			);

		} );

		// PUBLIC
		QUnit.test( 'isAmbientLight', ( assert ) => {

			const object = new AmbientLight();
			assert.ok(
				object.isAmbientLight,
				'AmbientLight.isAmbientLight should be true'
			);

		} );

		// OTHERS
		QUnit.test( 'Standard light tests', ( assert ) => {

			runStdLightTests( assert, lights );

		} );

	} );

} );
