// @ts-nocheck - three's QUnit test, ported mechanically (QUnit shim in tests/math/qunit-shim.ts); untyped on purpose.
// Ported from three.js r187 test/unit/src/animation/AnimationMixer.tests.js
import { QUnit, zero3, one3, two3 } from '../../../tests/math/qunit-shim.ts';
import { AnimationMixer } from './AnimationMixer.ts';

import { EventDispatcher } from '../core/EventDispatcher.ts';
import { AnimationClip } from './AnimationClip.ts';
import { VectorKeyframeTrack } from './tracks/VectorKeyframeTrack.ts';
import { Object3D } from '../core/Object3D.ts';

function getClips( pos1, pos2, scale1, scale2, dur ) {

	const clips = [];

	let track = new VectorKeyframeTrack( '.scale', [ 0, dur ], [ scale1.x, scale1.y, scale1.z, scale2.x, scale2.y, scale2.z ] );
	clips.push( new AnimationClip( 'scale', dur, [ track ] ) );

	track = new VectorKeyframeTrack( '.position', [ 0, dur ], [ pos1.x, pos1.y, pos1.z, pos2.x, pos2.y, pos2.z ] );
	clips.push( new AnimationClip( 'position', dur, [ track ] ) );

	return clips;

}

export default QUnit.module( 'Animation', () => {

	QUnit.module( 'AnimationMixer', () => {

		// INHERITANCE
		QUnit.test( 'Extending', ( assert ) => {

			const object = new AnimationMixer();
			assert.strictEqual(
				object instanceof EventDispatcher, true,
				'AnimationMixer extends from EventDispatcher'
			);

		} );

		// INSTANCING
		QUnit.test( 'Instancing', ( assert ) => {

			const object = new AnimationMixer();
			assert.ok( object, 'Can instantiate a AnimationMixer.' );

		} );

		// PUBLIC

		QUnit.test( 'stopAllAction', ( assert ) => {

			const obj = new Object3D();
			const animMixer = new AnimationMixer( obj );
			const clips = getClips( zero3, one3, two3, one3, 1 );
			const actionA = animMixer.clipAction( clips[ 0 ] );
			const actionB = animMixer.clipAction( clips[ 1 ] );

			actionA.play();
			actionB.play();
			animMixer.update( 0.1 );
			animMixer.stopAllAction();

			assert.ok(
				! actionA.isRunning() &&
				! actionB.isRunning(),
				'All actions stopped' );
			assert.ok(
				obj.position.x == 0 &&
				obj.position.y == 0 &&
				obj.position.z == 0,
				'Position reset as expected'
			);
			assert.ok(
				obj.scale.x == 1 &&
				obj.scale.y == 1 &&
				obj.scale.z == 1,
				'Scale reset as expected'
			);

		} );

		QUnit.test( 'getRoot', ( assert ) => {

			const obj = new Object3D();
			const animMixer = new AnimationMixer( obj );
			assert.strictEqual( obj, animMixer.getRoot(), 'Get original root object' );

		} );

	} );

} );
