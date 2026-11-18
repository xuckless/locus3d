// A line and a translucent quad visualizing a Plane; behaviour-identical to three.js PlaneHelper.
// Translated from three.js r187 src/helpers/PlaneHelper.js
//
// locus3d: the body of the updateMatrixWorld override (position/scale/orientation from the plane) is `updatePlaneHelperTransform`,
// which core/update-hooks.ts runs for deferred renders, where updateMatrixWorld is never called on main.

import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import { MeshBasicMaterial } from '../materials/MeshBasicMaterial.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import type { Plane } from '../math/Plane.ts';
import { Line } from '../objects/Line.ts';
import { Mesh } from '../objects/Mesh.ts';
import { registerUpdateHook } from '../core/update-hooks.ts';

/** The part of PlaneHelper.updateMatrixWorld before its call to super. */
const updatePlaneHelperTransform = ( helper: PlaneHelper ): void => {

  helper.position.set( 0, 0, 0 );

  helper.scale.set( 0.5 * helper.size, 0.5 * helper.size, 1 );

  helper.lookAt( helper.plane.normal );

  helper.translateZ( - helper.plane.constant );

};

export class PlaneHelper extends Line {

  /** The plane being visualized. */
  declare plane: Plane;
  /** The side length of plane helper. */
  declare size: number;

  constructor( plane: Plane, size = 1, hex: ColorRepresentation = 0xffff00 ) {

    const color = hex;

    const positions = [ 1, - 1, 0, - 1, 1, 0, - 1, - 1, 0, 1, 1, 0, - 1, 1, 0, - 1, - 1, 0, 1, - 1, 0, 1, 1, 0 ];

    const geometry = new BufferGeometry();
    geometry.setAttribute( 'position', new Float32BufferAttribute( positions, 3 ) );
    geometry.computeBoundingSphere();

    super( geometry, new LineBasicMaterial( { color: color, toneMapped: false } ) );

    this.type = 'PlaneHelper';

    this.plane = plane;

    this.size = size;

    const positions2 = [ 1, 1, 0, - 1, 1, 0, - 1, - 1, 0, 1, 1, 0, - 1, - 1, 0, 1, - 1, 0 ];

    const geometry2 = new BufferGeometry();
    geometry2.setAttribute( 'position', new Float32BufferAttribute( positions2, 3 ) );
    geometry2.computeBoundingSphere();

    this.add( new Mesh( geometry2, new MeshBasicMaterial( { color: color, opacity: 0.2, transparent: true, depthWrite: false, toneMapped: false } ) ) );

    registerUpdateHook( this, 'before', updatePlaneHelperTransform );

  }

  override updateMatrixWorld( force?: boolean ): void {

    updatePlaneHelperTransform( this );

    super.updateMatrixWorld( force );

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.geometry.dispose();
    ( this.material as LineBasicMaterial ).dispose();
    ( this.children[ 0 ] as Mesh ).geometry.dispose();
    ( ( this.children[ 0 ] as Mesh ).material as MeshBasicMaterial ).dispose();

  }

}
