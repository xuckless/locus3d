// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/renderers/WebGLRenderTarget.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { WebGLRenderTarget } from './WebGLRenderTarget.ts';

import { EventDispatcher } from '../core/EventDispatcher.ts';
import { NearestFilter } from '../constants.ts';

export default QUnit.module( 'Renderers', () => {

	QUnit.module( 'WebGLRenderTarget', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new WebGLRenderTarget();
			assert.strictEqual(
				object instanceof EventDispatcher, true,
				'WebGLRenderTarget extends from EventDispatcher'
			);

			const options = new WebGLRenderTarget( 1, 1, { magFilter: NearestFilter } );
			assert.ok( options.width === 1 && options.height === 1 && options.texture.magFilter === NearestFilter, 'Can instantiate a WebGLRenderTarget with texture options.' );

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new WebGLRenderTarget();
			assert.ok( object, 'Can instantiate a WebGLRenderTarget.' );

		} );

		// PUBLIC

		QUnit.test( 'dispose', ( assert ) => {

			assert.expect( 0 );

			const object = new WebGLRenderTarget();
			object.dispose();

		} );

	} );

} );
