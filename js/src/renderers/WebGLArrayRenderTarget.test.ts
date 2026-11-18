// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/renderers/WebGLArrayRenderTarget.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { NearestFilter } from '../constants.ts';
import { WebGLArrayRenderTarget } from './WebGLArrayRenderTarget.ts';

import { WebGLRenderTarget } from './WebGLRenderTarget.ts';

export default QUnit.module( 'Renderers', () => {

	QUnit.module( 'WebGLArrayRenderTarget', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new WebGLArrayRenderTarget();
			assert.strictEqual(
				object instanceof WebGLRenderTarget, true,
				'WebGLArrayRenderTarget extends from WebGLRenderTarget'
			);

			const options = new WebGLArrayRenderTarget( 1, 1, 1, { magFilter: NearestFilter } );
			assert.ok( options.width === 1 && options.height === 1 && options.depth === 1 && options.texture.magFilter === NearestFilter, 'Can instantiate a WebGLArrayRenderTarget with texture options.' );

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new WebGLArrayRenderTarget();
			assert.ok( object, 'Can instantiate a WebGLArrayRenderTarget.' );

		} );

	} );

} );
