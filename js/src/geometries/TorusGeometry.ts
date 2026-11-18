// A torus (or partial torus) as indexed triangles with normals and uvs.
// Translated from three.js r187 src/geometries/TorusGeometry.js

import { BufferGeometry } from '../core/BufferGeometry.ts';
import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { Vector3 } from '../math/Vector3.ts';

export class TorusGeometry extends BufferGeometry {

  declare readonly type: string | 'TorusGeometry';
  declare readonly parameters: {
    readonly radius: number;
    readonly tube: number;
    readonly radialSegments: number;
    readonly tubularSegments: number;
    readonly arc: number;
    readonly thetaStart: number;
    readonly thetaLength: number;
  };

  constructor( radius = 1, tube = 0.4, radialSegments = 12, tubularSegments = 48, arc = Math.PI * 2, thetaStart = 0, thetaLength = Math.PI * 2 ) {

    super();

    ( this as { type: string } ).type = 'TorusGeometry';

    ( this as { parameters: TorusGeometry[ 'parameters' ] } ).parameters = {
      radius: radius,
      tube: tube,
      radialSegments: radialSegments,
      tubularSegments: tubularSegments,
      arc: arc,
      thetaStart: thetaStart,
      thetaLength: thetaLength,
    };

    radialSegments = Math.floor( radialSegments );
    tubularSegments = Math.floor( tubularSegments );

    // buffers

    const indices: number[] = [];
    const vertices: number[] = [];
    const normals: number[] = [];
    const uvs: number[] = [];

    // helper variables

    const center = new Vector3();
    const vertex = new Vector3();
    const normal = new Vector3();

    // generate vertices, normals and uvs

    for ( let j = 0; j <= radialSegments; j ++ ) {

      const v = thetaStart + ( j / radialSegments ) * thetaLength;

      for ( let i = 0; i <= tubularSegments; i ++ ) {

        const u = i / tubularSegments * arc;

        // vertex

        vertex.x = ( radius + tube * Math.cos( v ) ) * Math.cos( u );
        vertex.y = ( radius + tube * Math.cos( v ) ) * Math.sin( u );
        vertex.z = tube * Math.sin( v );

        vertices.push( vertex.x, vertex.y, vertex.z );

        // normal

        center.x = radius * Math.cos( u );
        center.y = radius * Math.sin( u );
        normal.subVectors( vertex, center ).normalize();

        normals.push( normal.x, normal.y, normal.z );

        // uv

        uvs.push( i / tubularSegments );
        uvs.push( j / radialSegments );

      }

    }

    // generate indices

    for ( let j = 1; j <= radialSegments; j ++ ) {

      for ( let i = 1; i <= tubularSegments; i ++ ) {

        // indices

        const a = ( tubularSegments + 1 ) * j + i - 1;
        const b = ( tubularSegments + 1 ) * ( j - 1 ) + i - 1;
        const c = ( tubularSegments + 1 ) * ( j - 1 ) + i;
        const d = ( tubularSegments + 1 ) * j + i;

        // faces

        indices.push( a, b, d );
        indices.push( b, c, d );

      }

    }

    // build geometry

    this.setIndex( indices );
    this.setAttribute( 'position', new Float32BufferAttribute( vertices, 3 ) );
    this.setAttribute( 'normal', new Float32BufferAttribute( normals, 3 ) );
    this.setAttribute( 'uv', new Float32BufferAttribute( uvs, 2 ) );

  }

  override copy( source: TorusGeometry ): this {

    super.copy( source );

    ( this as { parameters: TorusGeometry[ 'parameters' ] } ).parameters = Object.assign( {}, source.parameters );

    return this;

  }

  static fromJSON( data: TorusGeometry[ 'parameters' ] | {} ): TorusGeometry {

    const d = data as TorusGeometry[ 'parameters' ];

    return new TorusGeometry( d.radius, d.tube, d.radialSegments, d.tubularSegments, d.arc, d.thetaStart, d.thetaLength );

  }

}
