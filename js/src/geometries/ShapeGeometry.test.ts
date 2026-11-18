// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/geometries/ShapeGeometry.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { ShapeGeometry } from './ShapeGeometry.ts';

import { Shape } from '../extras/core/Shape.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
// import { runStdGeometryTests } from '../../../tests/math/qunit-geometry-utils.ts';

export default QUnit.module( 'Geometries', () => {

	QUnit.module( 'ShapeGeometry', ( hooks ) => {

		let geometries = undefined; // eslint-disable-line no-unused-vars
		hooks.beforeEach( function () {

			const triangleShape = new Shape();
			triangleShape.moveTo( 0, - 1 );
			triangleShape.lineTo( 1, 1 );
			triangleShape.lineTo( - 1, 1 );

			geometries = [
				new ShapeGeometry( triangleShape ),
			];

		} );

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new ShapeGeometry();
			assert.strictEqual(
				object instanceof BufferGeometry, true,
				'ShapeGeometry extends from BufferGeometry'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new ShapeGeometry();
			assert.ok( object, 'Can instantiate a ShapeGeometry.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new ShapeGeometry();
			assert.ok(
				object.type === 'ShapeGeometry',
				'ShapeGeometry.type should be ShapeGeometry'
			);

		} );

	} );

} );
