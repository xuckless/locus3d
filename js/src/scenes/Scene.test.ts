// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/scenes/Scene.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Scene } from './Scene.ts';
import { Object3D } from '../core/Object3D.ts';

export default QUnit.module( 'Scenes', () => {

	QUnit.module( 'Scene', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new Scene();
			assert.strictEqual(
				object instanceof Object3D, true,
				'Scene extends from Object3D'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new Scene();
			assert.ok( object, 'Can instantiate a Scene.' );

		} );

		// PUBLIC
		QUnit.test( 'isScene', ( assert ) => {

			const object = new Scene();
			assert.ok(
				object.isScene,
				'Scene.isScene should be true'
			);

		} );

	} );

} );
