// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/core/GLBufferAttribute.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { GLBufferAttribute } from './GLBufferAttribute.ts';

export default QUnit.module( 'Core', () => {

	QUnit.module( 'GLBufferAttribute', () => {

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new GLBufferAttribute();
			assert.ok( object, 'Can instantiate a GLBufferAttribute.' );

		} );

		// PUBLIC
		QUnit.test( 'isGLBufferAttribute', ( assert ) => {

			const object = new GLBufferAttribute();
			assert.ok(
				object.isGLBufferAttribute,
				'GLBufferAttribute.isGLBufferAttribute should be true'
			);

		} );

	} );

} );
