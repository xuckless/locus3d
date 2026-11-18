// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/lights/PointLightShadow.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { PointLightShadow } from './PointLightShadow.ts';

import { LightShadow } from './LightShadow.ts';

export default QUnit.module( 'Lights', () => {

	QUnit.module( 'PointLightShadow', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new PointLightShadow();
			assert.strictEqual(
				object instanceof LightShadow, true,
				'PointLightShadow extends from LightShadow'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new PointLightShadow();
			assert.ok( object, 'Can instantiate a PointLightShadow.' );

		} );

		// PUBLIC
		QUnit.test( 'isPointLightShadow', ( assert ) => {

			const object = new PointLightShadow();
			assert.ok(
				object.isPointLightShadow,
				'PointLightShadow.isPointLightShadow should be true'
			);

		} );

	} );

} );
