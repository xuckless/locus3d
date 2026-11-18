// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/objects/LineSegments.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Object3D } from '../core/Object3D.ts';
import { Line } from '../objects/Line.ts';
import { LineSegments } from '../objects/LineSegments.ts';

export default QUnit.module( 'Objects', () => {

	QUnit.module( 'LineSegments', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const lineSegments = new LineSegments();
			assert.strictEqual( lineSegments instanceof Object3D, true, 'LineSegments extends from Object3D' );
			assert.strictEqual( lineSegments instanceof Line, true, 'LineSegments extends from Line' );

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new LineSegments();
			assert.ok( object, 'Can instantiate a LineSegments.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new LineSegments();
			assert.ok(
				object.type === 'LineSegments',
				'LineSegments.type should be LineSegments'
			);

		} );

		// PUBLIC
		QUnit.test( 'isLineSegments', ( assert ) => {

			const object = new LineSegments();
			assert.ok(
				object.isLineSegments,
				'LineSegments.isLineSegments should be true'
			);

		} );

	} );

} );
