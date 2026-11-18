// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/geometries/WireframeGeometry.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { WireframeGeometry } from './WireframeGeometry.ts';

import { BufferGeometry } from '../core/BufferGeometry.ts';
// import { runStdGeometryTests } from '../../../tests/math/qunit-geometry-utils.ts';

export default QUnit.module( 'Geometries', () => {

	QUnit.module( 'WireframeGeometry', ( hooks ) => {

		let geometries = undefined; // eslint-disable-line no-unused-vars
		hooks.beforeEach( function () {

			geometries = [
				new WireframeGeometry()
			];

		} );

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new WireframeGeometry();
			assert.strictEqual(
				object instanceof BufferGeometry, true,
				'WireframeGeometry extends from BufferGeometry'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new WireframeGeometry();
			assert.ok( object, 'Can instantiate a WireframeGeometry.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new WireframeGeometry();
			assert.ok(
				object.type === 'WireframeGeometry',
				'WireframeGeometry.type should be WireframeGeometry'
			);

		} );

	} );

} );
