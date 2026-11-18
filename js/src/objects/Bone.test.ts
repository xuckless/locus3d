// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/objects/Bone.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Bone } from '../objects/Bone.ts';

import { Object3D } from '../core/Object3D.ts';

export default QUnit.module( 'Objects', () => {

	QUnit.module( 'Bone', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const bone = new Bone();
			assert.strictEqual(
				bone instanceof Object3D, true,
				'Bone extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new Bone();
			assert.ok( object, 'Can instantiate a Bone.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new Bone();
			assert.ok(
				object.type === 'Bone',
				'Bone.type should be Bone'
			);

		} );

		// PUBLIC
		QUnit.test( 'isBone', ( assert ) => {

			const object = new Bone();
			assert.ok(
				object.isBone,
				'Bone.isBone should be true'
			);

		} );


	} );

} );
