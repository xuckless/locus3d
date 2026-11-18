// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/loaders/Cache.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { Cache } from './Cache.ts';

export default QUnit.module( 'Loaders', () => {

	QUnit.module( 'Cache', () => {

		// PROPERTIES
		QUnit.test( 'enabled', ( assert ) => {

			const actual = Cache.enabled;
			const expected = false;
			assert.strictEqual( actual, expected, 'Cache defines enabled.' );

		} );

		QUnit.test( 'files', ( assert ) => {

			const actual = Cache.files;
			const expected = {};
			assert.deepEqual( actual, expected, 'Cache defines files.' );

		} );

	} );

} );
