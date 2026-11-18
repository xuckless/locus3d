// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/materials/MeshMatcapMaterial.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { MeshMatcapMaterial } from './MeshMatcapMaterial.ts';

import { Material } from './Material.ts';

export default QUnit.module( 'Materials', () => {

	QUnit.module( 'MeshMatcapMaterial', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new MeshMatcapMaterial();

			assert.strictEqual(
				object instanceof Material, true,
				'MeshMatcapMaterial extends from Material'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new MeshMatcapMaterial();
			assert.ok( object, 'Can instantiate a MeshMatcapMaterial.' );

		} );

		// PROPERTIES
		QUnit.test( 'defines', ( assert ) => {

			const actual = new MeshMatcapMaterial().defines;
			const expected = { 'MATCAP': '' };
			assert.deepEqual( actual, expected, 'Contains a MATCAP definition.' );

		} );

		QUnit.test( 'type', ( assert ) => {

			const object = new MeshMatcapMaterial();
			assert.ok(
				object.type === 'MeshMatcapMaterial',
				'MeshMatcapMaterial.type should be MeshMatcapMaterial'
			);

		} );

		// PUBLIC
		QUnit.test( 'isMeshMatcapMaterial', ( assert ) => {

			const object = new MeshMatcapMaterial();
			assert.ok(
				object.isMeshMatcapMaterial,
				'MeshMatcapMaterial.isMeshMatcapMaterial should be true'
			);

		} );

	} );

} );
