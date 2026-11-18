// A flat circle (or sector) as a triangle fan with normals and uvs.
// Translated from three.js r187 src/geometries/CircleGeometry.js

import { BufferGeometry } from '../core/BufferGeometry.ts';
import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Vector2 } from '../math/Vector2.ts';

export class CircleGeometry extends BufferGeometry {

  declare readonly type: string | 'CircleGeometry';
  declare readonly parameters: {
    readonly radius: number;
    readonly segments: number;
    readonly thetaStart: number;
    readonly thetaLength: number;
  };

  constructor( radius = 1, segments = 32, thetaStart = 0, thetaLength = Math.PI * 2 ) {

    super();

    ( this as { type: string } ).type = 'CircleGeometry';

    ( this as { parameters: CircleGeometry[ 'parameters' ] } ).parameters = {
      radius: radius,
      segments: segments,
      thetaStart: thetaStart,
      thetaLength: thetaLength
    };

    segments = Math.max( 3, segments );

    // buffers

    const indices: number[] = [];
    const vertices: number[] = [];
    const normals: number[] = [];
    const uvs: number[] = [];

    // helper variables

    const vertex = new Vector3();
    const uv = new Vector2();

    // center point

    vertices.push( 0, 0, 0 );
    normals.push( 0, 0, 1 );
    uvs.push( 0.5, 0.5 );

    for ( let s = 0, i = 3; s <= segments; s ++, i += 3 ) {

      const segment = thetaStart + s / segments * thetaLength;

      // vertex

      vertex.x = radius * Math.cos( segment );
      vertex.y = radius * Math.sin( segment );

      vertices.push( vertex.x, vertex.y, vertex.z );

      // normal

      normals.push( 0, 0, 1 );

      // uvs

      uv.x = ( vertices[ i ]! / radius + 1 ) / 2;
      uv.y = ( vertices[ i + 1 ]! / radius + 1 ) / 2;

      uvs.push( uv.x, uv.y );

    }

    // indices

    for ( let i = 1; i <= segments; i ++ ) {

      indices.push( i, i + 1, 0 );

    }

    // build geometry

    this.setIndex( indices );
    this.setAttribute( 'position', new Float32BufferAttribute( vertices, 3 ) );
    this.setAttribute( 'normal', new Float32BufferAttribute( normals, 3 ) );
    this.setAttribute( 'uv', new Float32BufferAttribute( uvs, 2 ) );

  }

  override copy( source: CircleGeometry ): this {

    super.copy( source );

    ( this as { parameters: CircleGeometry[ 'parameters' ] } ).parameters = Object.assign( {}, source.parameters );

    return this;

  }

  static fromJSON( data: CircleGeometry[ 'parameters' ] | {} ): CircleGeometry {

    const d = data as CircleGeometry[ 'parameters' ];

    return new CircleGeometry( d.radius, d.segments, d.thetaStart, d.thetaLength );

  }

}
