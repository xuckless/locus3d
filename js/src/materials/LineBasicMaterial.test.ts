// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/materials/LineBasicMaterial.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { LineBasicMaterial } from './LineBasicMaterial.ts';

import { Material } from './Material.ts';

export default QUnit.module( 'Materials', () => {

	QUnit.module( 'LineBasicMaterial', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new LineBasicMaterial();
			assert.strictEqual(
				object instanceof Material, true,
				'LineBasicMaterial extends from Material'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new LineBasicMaterial();
			assert.ok( object, 'Can instantiate a LineBasicMaterial.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new LineBasicMaterial();
			assert.ok(
				object.type === 'LineBasicMaterial',
				'LineBasicMaterial.type should be LineBasicMaterial'
			);

		} );

		// PUBLIC
		QUnit.test( 'isLineBasicMaterial', ( assert ) => {

			const object = new LineBasicMaterial();
			assert.ok(
				object.isLineBasicMaterial,
				'LineBasicMaterial.isLineBasicMaterial should be true'
			);

		} );

	} );

} );
