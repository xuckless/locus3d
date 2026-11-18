// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/objects/LineLoop.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Object3D } from '../core/Object3D.ts';
import { Line } from '../objects/Line.ts';
import { LineLoop } from '../objects/LineLoop.ts';

export default QUnit.module( 'Objects', () => {

	QUnit.module( 'LineLoop', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const lineLoop = new LineLoop();

			assert.strictEqual( lineLoop instanceof Object3D, true, 'LineLoop extends from Object3D' );
			assert.strictEqual( lineLoop instanceof Line, true, 'LineLoop extends from Line' );

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new LineLoop();
			assert.ok( object, 'Can instantiate a LineLoop.' );

		} );

		// PROPERTIES
		QUnit.test( 'type', ( assert ) => {

			const object = new LineLoop();
			assert.ok(
				object.type === 'LineLoop',
				'LineLoop.type should be LineLoop'
			);

		} );

		// PUBLIC
		QUnit.test( 'isLineLoop', ( assert ) => {

			const object = new LineLoop();
			assert.ok(
				object.isLineLoop,
				'LineLoop.isLineLoop should be true'
			);

		} );

	} );

} );
