// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/materials/ShadowMaterial.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { ShadowMaterial } from './ShadowMaterial.ts';

import { Material } from './Material.ts';

export default QUnit.module( 'Materials', () => {

	QUnit.module( 'ShadowMaterial', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new ShadowMaterial();
			assert.strictEqual(
				object instanceof Material, true,
				'ShadowMaterial extends from Material'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new ShadowMaterial();
			assert.ok( object, 'Can instantiate a ShadowMaterial.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new ShadowMaterial();
			assert.ok(
				object.type === 'ShadowMaterial',
				'ShadowMaterial.type should be ShadowMaterial'
			);

		} );

		// PUBLIC
		QUnit.test( 'isShadowMaterial', ( assert ) => {

			const object = new ShadowMaterial();
			assert.ok(
				object.isShadowMaterial,
				'ShadowMaterial.isShadowMaterial should be true'
			);

		} );

	} );

} );
