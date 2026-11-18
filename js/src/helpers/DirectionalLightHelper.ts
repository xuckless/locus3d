// Visualizes a DirectionalLight: a plane and a line for its position and direction; behaviour-identical to three.js DirectionalLightHelper.
// Translated from three.js r187 src/helpers/DirectionalLightHelper.js

import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { Object3D } from '../core/Object3D.ts';
import type { DirectionalLight } from '../lights/DirectionalLight.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Line } from '../objects/Line.ts';

const _v1 = /*@__PURE__*/ new Vector3();
const _v2 = /*@__PURE__*/ new Vector3();
const _v3 = /*@__PURE__*/ new Vector3();

export class DirectionalLightHelper extends Object3D {

  /** The light being visualized. */
  declare light: DirectionalLight;
  /** The color parameter passed in the constructor; if undefined, the helper takes the color of the light. */
  declare color: ColorRepresentation | undefined;
  /** The line showing the location of the directional light. */
  declare lightPlane: Line;
  /** The target line of the directional light. */
  declare targetLine: Line;

  constructor( light: DirectionalLight, size?: number, color?: ColorRepresentation ) {

    super();

    this.light = light;

    this.matrix = light.matrixWorld;
    this.matrixAutoUpdate = false;

    this.color = color;

    this.type = 'DirectionalLightHelper';

    if ( size === undefined ) size = 1;

    let geometry = new BufferGeometry();
    geometry.setAttribute( 'position', new Float32BufferAttribute( [
      - size, size, 0,
      size, size, 0,
      size, - size, 0,
      - size, - size, 0,
      - size, size, 0,
    ], 3 ) );

    const material = new LineBasicMaterial( { fog: false, toneMapped: false } );

    this.lightPlane = new Line( geometry, material );
    this.add( this.lightPlane );

    geometry = new BufferGeometry();
    geometry.setAttribute( 'position', new Float32BufferAttribute( [ 0, 0, 0, 0, 0, 1 ], 3 ) );

    this.targetLine = new Line( geometry, material );
    this.add( this.targetLine );

    this.update();

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.lightPlane.geometry.dispose();
    ( this.lightPlane.material as LineBasicMaterial ).dispose();
    this.targetLine.geometry.dispose();
    ( this.targetLine.material as LineBasicMaterial ).dispose();

  }

  /** Updates the helper to match the position and direction of the light being visualized. */
  update(): void {

    this.matrixWorldNeedsUpdate = true;

    this.light.updateWorldMatrix( true, false );
    this.light.target.updateWorldMatrix( true, false );

    _v1.setFromMatrixPosition( this.light.matrixWorld );
    _v2.setFromMatrixPosition( this.light.target.matrixWorld );
    _v3.subVectors( _v2, _v1 );

    this.lightPlane.lookAt( _v2 );

    if ( this.color !== undefined ) {

      ( this.lightPlane.material as LineBasicMaterial ).color.set( this.color );
      ( this.targetLine.material as LineBasicMaterial ).color.set( this.color );

    } else {

      ( this.lightPlane.material as LineBasicMaterial ).color.copy( this.light.color );
      ( this.targetLine.material as LineBasicMaterial ).color.copy( this.light.color );

    }

    this.targetLine.lookAt( _v2 );
    this.targetLine.scale.z = _v3.length();

  }

}
