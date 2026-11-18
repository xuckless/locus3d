// A flat ring (annulus or sector) as indexed triangles with normals and uvs.
// Translated from three.js r187 src/geometries/RingGeometry.js

import { BufferGeometry } from '../core/BufferGeometry.ts';
import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { Vector2 } from '../math/Vector2.ts';
import { Vector3 } from '../math/Vector3.ts';

export class RingGeometry extends BufferGeometry {

  declare readonly type: string | 'RingGeometry';
  declare readonly parameters: {
    readonly innerRadius: number;
    readonly outerRadius: number;
    readonly thetaSegments: number;
    readonly phiSegments: number;
    readonly thetaStart: number;
    readonly thetaLength: number;
  };

  constructor( innerRadius = 0.5, outerRadius = 1, thetaSegments = 32, phiSegments = 1, thetaStart = 0, thetaLength = Math.PI * 2 ) {

    super();

    ( this as { type: string } ).type = 'RingGeometry';

    ( this as { parameters: RingGeometry[ 'parameters' ] } ).parameters = {
      innerRadius: innerRadius,
      outerRadius: outerRadius,
      thetaSegments: thetaSegments,
      phiSegments: phiSegments,
      thetaStart: thetaStart,
      thetaLength: thetaLength
    };

    thetaSegments = Math.max( 3, thetaSegments );
    phiSegments = Math.max( 1, phiSegments );

    // buffers

    const indices: number[] = [];
    const vertices: number[] = [];
    const normals: number[] = [];
    const uvs: number[] = [];

    // some helper variables

    let radius = innerRadius;
    const radiusStep = ( ( outerRadius - innerRadius ) / phiSegments );
    const vertex = new Vector3();
    const uv = new Vector2();

    // generate vertices, normals and uvs

    for ( let j = 0; j <= phiSegments; j ++ ) {

      for ( let i = 0; i <= thetaSegments; i ++ ) {

        // values are generate from the inside of the ring to the outside

        const segment = thetaStart + i / thetaSegments * thetaLength;

        // vertex

        vertex.x = radius * Math.cos( segment );
        vertex.y = radius * Math.sin( segment );

        vertices.push( vertex.x, vertex.y, vertex.z );

        // normal

        normals.push( 0, 0, 1 );

        // uv

        uv.x = ( vertex.x / outerRadius + 1 ) / 2;
        uv.y = ( vertex.y / outerRadius + 1 ) / 2;

        uvs.push( uv.x, uv.y );

      }

      // increase the radius for next row of vertices

      radius += radiusStep;

    }

    // indices

    for ( let j = 0; j < phiSegments; j ++ ) {

      const thetaSegmentLevel = j * ( thetaSegments + 1 );

      for ( let i = 0; i < thetaSegments; i ++ ) {

        const segment = i + thetaSegmentLevel;

        const a = segment;
        const b = segment + thetaSegments + 1;
        const c = segment + thetaSegments + 2;
        const d = segment + 1;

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

  override copy( source: RingGeometry ): this {

    super.copy( source );

    ( this as { parameters: RingGeometry[ 'parameters' ] } ).parameters = Object.assign( {}, source.parameters );

    return this;

  }

  static fromJSON( data: RingGeometry[ 'parameters' ] | {} ): RingGeometry {

    const d = data as RingGeometry[ 'parameters' ];

    return new RingGeometry( d.innerRadius, d.outerRadius, d.thetaSegments, d.phiSegments, d.thetaStart, d.thetaLength );

  }

}
