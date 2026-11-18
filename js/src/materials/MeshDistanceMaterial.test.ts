// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/materials/MeshDistanceMaterial.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { MeshDistanceMaterial } from './MeshDistanceMaterial.ts';

import { Material } from './Material.ts';

export default QUnit.module( 'Materials', () => {

	QUnit.module( 'MeshDistanceMaterial', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new MeshDistanceMaterial();
			assert.strictEqual(
				object instanceof Material, true,
				'MeshDistanceMaterial extends from Material'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new MeshDistanceMaterial();
			assert.ok( object, 'Can instantiate a MeshDistanceMaterial.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new MeshDistanceMaterial();
			assert.ok(
				object.type === 'MeshDistanceMaterial',
				'MeshDistanceMaterial.type should be MeshDistanceMaterial'
			);

		} );

		// PUBLIC
		QUnit.test( 'isMeshDistanceMaterial', ( assert ) => {

			const object = new MeshDistanceMaterial();
			assert.ok(
				object.isMeshDistanceMaterial,
				'MeshDistanceMaterial.isMeshDistanceMaterial should be true'
			);

		} );

	} );

} );
