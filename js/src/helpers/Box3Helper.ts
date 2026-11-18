// A wireframe visualizing a Box3; behaviour-identical to three.js Box3Helper.
// Translated from three.js r187 src/helpers/Box3Helper.js
//
// locus3d: the body of the updateMatrixWorld override (position/scale from the box) is `updateBox3HelperTransform`, which
// core/update-hooks.ts runs for deferred renders, where updateMatrixWorld is never called on main.

import { BufferAttribute, Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import type { Box3 } from '../math/Box3.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { LineSegments } from '../objects/LineSegments.ts';
import { registerUpdateHook } from '../core/update-hooks.ts';

/** The part of Box3Helper.updateMatrixWorld before its call to super; false when the box is empty (three then returns early). */
const updateBox3HelperTransform = ( helper: Box3Helper ): boolean => {

  const box = helper.box;

  if ( box.isEmpty() ) return false;

  box.getCenter( helper.position );

  box.getSize( helper.scale );

  helper.scale.multiplyScalar( 0.5 );

  return true;

};

export class Box3Helper extends LineSegments {

  /** The box being visualized. */
  declare box: Box3;

  constructor( box: Box3, color: ColorRepresentation = 0xffff00 ) {

    const indices = new Uint16Array( [ 0, 1, 1, 2, 2, 3, 3, 0, 4, 5, 5, 6, 6, 7, 7, 4, 0, 4, 1, 5, 2, 6, 3, 7 ] );

    const positions = [ 1, 1, 1, - 1, 1, 1, - 1, - 1, 1, 1, - 1, 1, 1, 1, - 1, - 1, 1, - 1, - 1, - 1, - 1, 1, - 1, - 1 ];

    const geometry = new BufferGeometry();

    geometry.setIndex( new BufferAttribute( indices, 1 ) );

    geometry.setAttribute( 'position', new Float32BufferAttribute( positions, 3 ) );

    super( geometry, new LineBasicMaterial( { color: color, toneMapped: false } ) );

    this.box = box;

    this.type = 'Box3Helper';

    this.geometry.computeBoundingSphere();

    registerUpdateHook( this, 'before', updateBox3HelperTransform );

  }

  override updateMatrixWorld( force?: boolean ): void {

    if ( ! updateBox3HelperTransform( this ) ) return;

    super.updateMatrixWorld( force );

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.geometry.dispose();
    ( this.material as LineBasicMaterial ).dispose();

  }

}
