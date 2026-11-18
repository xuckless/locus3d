// A two-dimensional polar grid of lines; behaviour-identical to three.js PolarGridHelper.
// Translated from three.js r187 src/helpers/PolarGridHelper.js

import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import { Color } from '../math/Color.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { LineSegments } from '../objects/LineSegments.ts';

export class PolarGridHelper extends LineSegments {

  constructor(
    radius = 10,
    sectors = 16,
    rings = 8,
    divisions = 64,
    color1: ColorRepresentation = 0x444444,
    color2: ColorRepresentation = 0x888888,
  ) {

    const c1 = new Color( color1 );
    const c2 = new Color( color2 );

    const vertices: number[] = [];
    const colors: number[] = [];

    // create the sectors

    if ( sectors > 1 ) {

      for ( let i = 0; i < sectors; i ++ ) {

        const v = ( i / sectors ) * ( Math.PI * 2 );

        const x = Math.sin( v ) * radius;
        const z = Math.cos( v ) * radius;

        vertices.push( 0, 0, 0 );
        vertices.push( x, 0, z );

        const color = ( i & 1 ) ? c1 : c2;

        colors.push( color.r, color.g, color.b );
        colors.push( color.r, color.g, color.b );

      }

    }

    // create the rings

    for ( let i = 0; i < rings; i ++ ) {

      const color = ( i & 1 ) ? c1 : c2;

      const r = radius - ( radius / rings * i );

      for ( let j = 0; j < divisions; j ++ ) {

        // first vertex

        let v = ( j / divisions ) * ( Math.PI * 2 );

        let x = Math.sin( v ) * r;
        let z = Math.cos( v ) * r;

        vertices.push( x, 0, z );
        colors.push( color.r, color.g, color.b );

        // second vertex

        v = ( ( j + 1 ) / divisions ) * ( Math.PI * 2 );

        x = Math.sin( v ) * r;
        z = Math.cos( v ) * r;

        vertices.push( x, 0, z );
        colors.push( color.r, color.g, color.b );

      }

    }

    const geometry = new BufferGeometry();
    geometry.setAttribute( 'position', new Float32BufferAttribute( vertices, 3 ) );
    geometry.setAttribute( 'color', new Float32BufferAttribute( colors, 3 ) );

    const material = new LineBasicMaterial( { vertexColors: true, toneMapped: false } );

    super( geometry, material );

    this.type = 'PolarGridHelper';

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.geometry.dispose();
    ( this.material as LineBasicMaterial ).dispose();

  }

}
