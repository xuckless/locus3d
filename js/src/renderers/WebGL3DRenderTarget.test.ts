// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/renderers/WebGL3DRenderTarget.tests.js
import { QUnit } from '../../../tests/math/qunit-shim.ts';
import { NearestFilter } from '../constants.ts';
import { WebGL3DRenderTarget } from './WebGL3DRenderTarget.ts';

import { WebGLRenderTarget } from './WebGLRenderTarget.ts';

export default QUnit.module( 'Renderers', () => {

	QUnit.module( 'WebGL3DRenderTarget', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new WebGL3DRenderTarget();
			assert.strictEqual(
				object instanceof WebGLRenderTarget, true,
				'WebGL3DRenderTarget extends from WebGLRenderTarget'
			);

			const options = new WebGL3DRenderTarget( 1, 1, 1, { magFilter: NearestFilter } );
			assert.ok( options.width === 1 && options.height === 1 && options.depth === 1 && options.texture.magFilter === NearestFilter, 'Can instantiate a WebGL3DRenderTarget with texture options.' );

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new WebGL3DRenderTarget();
			assert.ok( object, 'Can instantiate a WebGL3DRenderTarget.' );

		} );

	} );

} );
