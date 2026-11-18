// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/core/RenderTarget3D.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { RenderTarget3D } from './RenderTarget3D.ts';

import { EventDispatcher } from './EventDispatcher.ts';
import { NearestFilter, RepeatWrapping } from '../constants.ts';

export default QUnit.module( 'Core', () => {

	QUnit.module( 'RenderTarget3D', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new RenderTarget3D();
			assert.strictEqual(
				object instanceof EventDispatcher, true,
				'RenderTarget3D extends from EventDispatcher'
			);

			const options = new RenderTarget3D( 1, 1, 1, { magFilter: NearestFilter, wrapR: RepeatWrapping } );
			assert.ok( options.width === 1 && options.height === 1 && options.depth === 1 && options.texture.magFilter === NearestFilter && options.texture.wrapR === RepeatWrapping, 'Can instantiate a RenderTarget3D with texture options.' );

		} );

	} );

} );
