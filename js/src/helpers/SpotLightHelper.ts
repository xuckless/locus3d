// Visualizes a SpotLight with a cone; behaviour-identical to three.js SpotLightHelper.
// Translated from three.js r187 src/helpers/SpotLightHelper.js

import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { Object3D } from '../core/Object3D.ts';
import type { SpotLight } from '../lights/SpotLight.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Vector3 } from '../math/Vector3.ts';
import { LineSegments } from '../objects/LineSegments.ts';

const _vector = /*@__PURE__*/ new Vector3();

export class SpotLightHelper extends Object3D {

  /** The light being visualized. */
  declare light: SpotLight;
  /** The color parameter passed in the constructor; if undefined, the helper takes the color of the light. */
  declare color: ColorRepresentation | undefined;
  /** The cone of the spot light. */
  declare cone: LineSegments;

  constructor( light: SpotLight, color?: ColorRepresentation ) {

    super();

    this.light = light;

    this.matrixAutoUpdate = false;

    this.color = color;

    this.type = 'SpotLightHelper';

    const geometry = new BufferGeometry();

    const positions = [
      0, 0, 0, 	0, 0, 1,
      0, 0, 0, 	1, 0, 1,
      0, 0, 0,	- 1, 0, 1,
      0, 0, 0, 	0, 1, 1,
      0, 0, 0,	0, - 1, 1,
    ];

    for ( let i = 0, j = 1, l = 32; i < l; i ++, j ++ ) {

      const p1 = ( i / l ) * Math.PI * 2;
      const p2 = ( j / l ) * Math.PI * 2;

      positions.push(
        Math.cos( p1 ), Math.sin( p1 ), 1,
        Math.cos( p2 ), Math.sin( p2 ), 1,
      );

    }

    geometry.setAttribute( 'position', new Float32BufferAttribute( positions, 3 ) );

    const material = new LineBasicMaterial( { fog: false, toneMapped: false } );

    this.cone = new LineSegments( geometry, material );
    this.add( this.cone );

    this.update();

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.cone.geometry.dispose();
    ( this.cone.material as LineBasicMaterial ).dispose();

  }

  /** Updates the helper to match the position and direction of the light being visualized. */
  update(): void {

    this.light.updateWorldMatrix( true, false );
    this.light.target.updateWorldMatrix( true, false );

    // update the local matrix based on the parent and light target transforms

    if ( this.parent ) {

      this.parent.updateWorldMatrix( true, false );

      this.matrix
        .copy( this.parent.matrixWorld )
        .invert()
        .multiply( this.light.matrixWorld );

    } else {

      this.matrix.copy( this.light.matrixWorld );

    }

    this.matrixWorldNeedsUpdate = true;

    const coneLength = this.light.distance ? this.light.distance : 1000;
    const coneWidth = coneLength * Math.tan( this.light.angle );

    this.cone.scale.set( coneWidth, coneWidth, coneLength );

    _vector.setFromMatrixPosition( this.light.target.matrixWorld );

    this.cone.lookAt( _vector );

    if ( this.color !== undefined ) {

      ( this.cone.material as LineBasicMaterial ).color.set( this.color );

    } else {

      ( this.cone.material as LineBasicMaterial ).color.copy( this.light.color );

    }

  }

}
