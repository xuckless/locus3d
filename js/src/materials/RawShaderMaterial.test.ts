// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/materials/RawShaderMaterial.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { RawShaderMaterial } from './RawShaderMaterial.ts';

import { ShaderMaterial } from './ShaderMaterial.ts';

export default QUnit.module( 'Materials', () => {

	QUnit.module( 'RawShaderMaterial', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new RawShaderMaterial();
			assert.strictEqual(
				object instanceof ShaderMaterial, true,
				'RawShaderMaterial extends from ShaderMaterial'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new RawShaderMaterial();
			assert.ok( object, 'Can instantiate a RawShaderMaterial.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new RawShaderMaterial();
			assert.ok(
				object.type === 'RawShaderMaterial',
				'RawShaderMaterial.type should be RawShaderMaterial'
			);

		} );

		// PUBLIC
		QUnit.test( 'isRawShaderMaterial', ( assert ) => {

			const object = new RawShaderMaterial();
			assert.ok(
				object.isRawShaderMaterial,
				'RawShaderMaterial.isRawShaderMaterial should be true'
			);

		} );

	} );

} );
