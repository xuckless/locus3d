// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/materials/LineDashedMaterial.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { LineDashedMaterial } from './LineDashedMaterial.ts';

import { Material } from './Material.ts';

export default QUnit.module( 'Materials', () => {

	QUnit.module( 'LineDashedMaterial', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new LineDashedMaterial();
			assert.strictEqual(
				object instanceof Material, true,
				'LineDashedMaterial extends from Material'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new LineDashedMaterial();
			assert.ok( object, 'Can instantiate a LineDashedMaterial.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new LineDashedMaterial();
			assert.ok(
				object.type === 'LineDashedMaterial',
				'LineDashedMaterial.type should be LineDashedMaterial'
			);

		} );

		// PUBLIC
		QUnit.test( 'isLineDashedMaterial', ( assert ) => {

			const object = new LineDashedMaterial();
			assert.ok(
				object.isLineDashedMaterial,
				'LineDashedMaterial.isLineDashedMaterial should be true'
			);

		} );

	} );

} );
