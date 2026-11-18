// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/materials/MeshDepthMaterial.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { MeshDepthMaterial } from './MeshDepthMaterial.ts';

import { Material } from './Material.ts';

export default QUnit.module( 'Materials', () => {

	QUnit.module( 'MeshDepthMaterial', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new MeshDepthMaterial();
			assert.strictEqual(
				object instanceof Material, true,
				'MeshDepthMaterial extends from Material'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new MeshDepthMaterial();
			assert.ok( object, 'Can instantiate a MeshDepthMaterial.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new MeshDepthMaterial();
			assert.ok(
				object.type === 'MeshDepthMaterial',
				'MeshDepthMaterial.type should be MeshDepthMaterial'
			);

		} );

		// PUBLIC
		QUnit.test( 'isMeshDepthMaterial', ( assert ) => {

			const object = new MeshDepthMaterial();
			assert.ok(
				object.isMeshDepthMaterial,
				'MeshDepthMaterial.isMeshDepthMaterial should be true'
			);

		} );

	} );

} );
