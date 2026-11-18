// A cone: a CylinderGeometry with a zero top radius.
// Translated from three.js r187 src/geometries/ConeGeometry.js

import { CylinderGeometry } from './CylinderGeometry.ts';

export class ConeGeometry extends CylinderGeometry {

  declare readonly type: string | 'ConeGeometry';
  // @types/three also lists radius, radiusTop and radiusBottom here; three's runtime object has only the constructor's own seven keys (the types are matched, see types.test.ts).
  declare readonly parameters: {
    readonly radius: number;
    readonly radiusTop: number;
    readonly radiusBottom: number;
    readonly height: number;
    readonly radialSegments: number;
    readonly heightSegments: number;
    readonly openEnded: boolean;
    readonly thetaStart: number;
    readonly thetaLength: number;
  };

  constructor( radius = 1, height = 1, radialSegments = 32, heightSegments = 1, openEnded = false, thetaStart = 0, thetaLength = Math.PI * 2 ) {

    super( 0, radius, height, radialSegments, heightSegments, openEnded, thetaStart, thetaLength );

    ( this as { type: string } ).type = 'ConeGeometry';

    ( this as { parameters: unknown } ).parameters = {
      radius: radius,
      height: height,
      radialSegments: radialSegments,
      heightSegments: heightSegments,
      openEnded: openEnded,
      thetaStart: thetaStart,
      thetaLength: thetaLength
    };

  }

  static override fromJSON( data: ConeGeometry[ 'parameters' ] | {} ): ConeGeometry {

    const d = data as ConeGeometry[ 'parameters' ];

    return new ConeGeometry( d.radius, d.height, d.radialSegments, d.heightSegments, d.openEnded, d.thetaStart, d.thetaLength );

  }

}
