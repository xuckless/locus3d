// Visualizes a HemisphereLight with a wireframe octahedron in its sky and ground colors; behaviour-identical to three.js HemisphereLightHelper.
// Translated from three.js r187 src/helpers/HemisphereLightHelper.js

import { BufferAttribute } from '../core/BufferAttribute.ts';
import { Object3D } from '../core/Object3D.ts';
import { OctahedronGeometry } from '../geometries/OctahedronGeometry.ts';
import type { HemisphereLight } from '../lights/HemisphereLight.ts';
import { MeshBasicMaterial } from '../materials/MeshBasicMaterial.ts';
import { Color } from '../math/Color.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Mesh } from '../objects/Mesh.ts';

const _vector = /*@__PURE__*/ new Vector3();
const _color1 = /*@__PURE__*/ new Color();
const _color2 = /*@__PURE__*/ new Color();

export class HemisphereLightHelper extends Object3D {

  /** The light being visualized. */
  declare light: HemisphereLight;
  /** The color parameter passed in the constructor; if undefined, the helper takes the colors of the light. */
  declare color: ColorRepresentation | undefined;
  /** The material of the helper's octahedron. */
  declare material: MeshBasicMaterial;

  constructor( light: HemisphereLight, size?: number, color?: ColorRepresentation ) {

    super();

    this.light = light;

    this.matrix = light.matrixWorld;
    this.matrixAutoUpdate = false;

    this.color = color;

    this.type = 'HemisphereLightHelper';

    const geometry = new OctahedronGeometry( size );
    geometry.rotateY( Math.PI * 0.5 );

    this.material = new MeshBasicMaterial( { wireframe: true, fog: false, toneMapped: false } );
    if ( this.color === undefined ) this.material.vertexColors = true;

    const position = geometry.getAttribute( 'position' );
    const colors = new Float32Array( position.count * 3 );

    geometry.setAttribute( 'color', new BufferAttribute( colors, 3 ) );

    this.add( new Mesh( geometry, this.material ) );

    this.update();

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    ( this.children[ 0 ] as Mesh ).geometry.dispose();
    ( ( this.children[ 0 ] as Mesh ).material as MeshBasicMaterial ).dispose();

  }

  /** Updates the helper to match the position and the colors of the light being visualized. */
  update(): void {

    const mesh = this.children[ 0 ] as Mesh;

    if ( this.color !== undefined ) {

      this.material.color.set( this.color );

    } else {

      const colors = mesh.geometry.getAttribute( 'color' ) as BufferAttribute;

      _color1.copy( this.light.color );
      _color2.copy( this.light.groundColor );

      for ( let i = 0, l = colors.count; i < l; i ++ ) {

        const color = ( i < ( l / 2 ) ) ? _color1 : _color2;

        colors.setXYZ( i, color.r, color.g, color.b );

      }

      colors.needsUpdate = true;

    }

    this.matrixWorldNeedsUpdate = true;

    this.light.updateWorldMatrix( true, false );

    mesh.lookAt( _vector.setFromMatrixPosition( this.light.matrixWorld ).negate() );

  }

}
