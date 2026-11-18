// A regular octahedron (subdividable) built on PolyhedronGeometry.
// Translated from three.js r187 src/geometries/OctahedronGeometry.js

import { PolyhedronGeometry } from './PolyhedronGeometry.ts';

export class OctahedronGeometry extends PolyhedronGeometry {

  declare readonly type: string | 'OctahedronGeometry';

  constructor( radius = 1, detail = 0 ) {

    const vertices = [
      1, 0, 0, 	- 1, 0, 0,	0, 1, 0,
      0, - 1, 0, 	0, 0, 1,	0, 0, - 1
    ];

    const indices = [
      0, 2, 4,	0, 4, 3,	0, 3, 5,
      0, 5, 2,	1, 2, 5,	1, 5, 3,
      1, 3, 4,	1, 4, 2
    ];

    super( vertices, indices, radius, detail );

    ( this as { type: string } ).type = 'OctahedronGeometry';

    ( this as { parameters: unknown } ).parameters = {
      radius: radius,
      detail: detail
    };

  }

  static override fromJSON( data: { radius?: number; detail?: number } ): OctahedronGeometry {

    return new OctahedronGeometry( data.radius, data.detail );

  }

}
