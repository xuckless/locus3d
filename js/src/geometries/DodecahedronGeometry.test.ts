// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/geometries/DodecahedronGeometry.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { DodecahedronGeometry } from './DodecahedronGeometry.ts';

import { PolyhedronGeometry } from './PolyhedronGeometry.ts';
import { runStdGeometryTests } from '../../../tests/math/qunit-geometry-utils.ts';

export default QUnit.module( 'Geometries', () => {

	QUnit.module( 'DodecahedronGeometry', ( hooks ) => {

		let geometries = undefined;
		hooks.beforeEach( function () {

			const parameters = {
				radius: 10,
				detail: undefined
			};

			geometries = [
				new DodecahedronGeometry(),
				new DodecahedronGeometry( parameters.radius ),
				new DodecahedronGeometry( parameters.radius, parameters.detail ),
			];

		} );

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new DodecahedronGeometry();
			assert.strictEqual(
				object instanceof PolyhedronGeometry, true,
				'DodecahedronGeometry extends from PolyhedronGeometry'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new DodecahedronGeometry();
			assert.ok( object, 'Can instantiate a DodecahedronGeometry.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new DodecahedronGeometry();
			assert.ok(
				object.type === 'DodecahedronGeometry',
				'DodecahedronGeometry.type should be DodecahedronGeometry'
			);

		} );

		// OTHERS
		QUnit.test( 'Standard geometry tests', ( assert ) => {

			runStdGeometryTests( assert, geometries );

		} );

	} );

} );
