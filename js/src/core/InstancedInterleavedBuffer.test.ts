// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/core/InstancedInterleavedBuffer.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { InstancedInterleavedBuffer } from './InstancedInterleavedBuffer.ts';

import { InterleavedBuffer } from './InterleavedBuffer.ts';

export default QUnit.module( 'Core', () => {

	QUnit.module( 'InstancedInterleavedBuffer', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new InstancedInterleavedBuffer();
			assert.strictEqual(
				object instanceof InterleavedBuffer, true,
				'InstancedInterleavedBuffer extends from InterleavedBuffer'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const array = new Float32Array( [ 1, 2, 3, 7, 8, 9 ] );
			const instance = new InstancedInterleavedBuffer( array, 3 );

			assert.ok( instance.meshPerAttribute === 1, 'ok' );

		} );

		// PUBLIC
		QUnit.test( 'isInstancedInterleavedBuffer', ( assert ) => {

			const object = new InstancedInterleavedBuffer();
			assert.ok(
				object.isInstancedInterleavedBuffer,
				'InstancedInterleavedBuffer.isInstancedInterleavedBuffer should be true'
			);

		} );

		QUnit.test( 'copy', ( assert ) => {

			const array = new Float32Array( [ 1, 2, 3, 7, 8, 9 ] );
			const instance = new InstancedInterleavedBuffer( array, 3 );
			const copiedInstance = instance.copy( instance );

			assert.ok( copiedInstance.meshPerAttribute === 1, 'additional attribute was copied' );

		} );

	} );

} );
