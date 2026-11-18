// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/objects/Group.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Group } from './Group.ts';
import { Object3D } from '../core/Object3D.ts';

export default QUnit.module( 'Objects', () => {

	QUnit.module( 'Group', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const group = new Group();
			assert.strictEqual(
				group instanceof Object3D, true,
				'Group extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new Group();
			assert.ok( object, 'Can instantiate a Group.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new Group();
			assert.ok(
				object.type === 'Group',
				'Group.type should be Group'
			);

		} );

		// PUBLIC
		QUnit.test( 'isGroup', ( assert ) => {

			const object = new Group();
			assert.ok(
				object.isGroup,
				'Group.isGroup should be true'
			);

		} );

	} );

} );
