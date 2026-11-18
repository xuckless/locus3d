// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/geometries/ConeGeometry.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { ConeGeometry } from './ConeGeometry.ts';

import { CylinderGeometry } from './CylinderGeometry.ts';
import { runStdGeometryTests } from '../../../tests/math/qunit-geometry-utils.ts';

export default QUnit.module( 'Geometries', () => {

	QUnit.module( 'ConeGeometry', ( hooks ) => {

		let geometries = undefined;
		hooks.beforeEach( function () {

			geometries = [
				new ConeGeometry(),
			];

		} );

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new ConeGeometry();
			assert.strictEqual(
				object instanceof CylinderGeometry, true,
				'ConeGeometry extends from CylinderGeometry'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new ConeGeometry();
			assert.ok( object, 'Can instantiate a ConeGeometry.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new ConeGeometry();
			assert.ok(
				object.type === 'ConeGeometry',
				'ConeGeometry.type should be ConeGeometry'
			);

		} );

		// OTHERS
		QUnit.test( 'Standard geometry tests', ( assert ) => {

			runStdGeometryTests( assert, geometries );

		} );

	} );

} );
