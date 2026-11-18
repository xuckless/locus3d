// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/geometries/ExtrudeGeometry.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { ExtrudeGeometry } from './ExtrudeGeometry.ts';

import { BufferGeometry } from '../core/BufferGeometry.ts';
// import { runStdGeometryTests } from '../../../tests/math/qunit-geometry-utils.ts';

export default QUnit.module( 'Geometries', () => {

	QUnit.module( 'ExtrudeGeometry', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new ExtrudeGeometry();
			assert.strictEqual(
				object instanceof BufferGeometry, true,
				'ExtrudeGeometry extends from BufferGeometry'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new ExtrudeGeometry();
			assert.ok( object, 'Can instantiate an ExtrudeGeometry.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new ExtrudeGeometry();
			assert.ok(
				object.type === 'ExtrudeGeometry',
				'ExtrudeGeometry.type should be ExtrudeGeometry'
			);

		} );

	} );

} );
