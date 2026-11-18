// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/lights/LightProbe.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { LightProbe } from './LightProbe.ts';

import { Light } from './Light.ts';

export default QUnit.module( 'Lights', () => {

	QUnit.module( 'LightProbe', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new LightProbe();
			assert.strictEqual(
				object instanceof Light, true,
				'LightProbe extends from Light'
			);

		} );

		// PUBLIC
		QUnit.test( 'isLightProbe', ( assert ) => {

			const object = new LightProbe();
			assert.ok(
				object.isLightProbe,
				'LightProbe.isLightProbe should be true'
			);

		} );

	} );

} );
