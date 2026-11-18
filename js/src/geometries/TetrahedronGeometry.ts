// A regular tetrahedron (subdividable) built on PolyhedronGeometry.
// Translated from three.js r187 src/geometries/TetrahedronGeometry.js

import { PolyhedronGeometry } from './PolyhedronGeometry.ts';

export class TetrahedronGeometry extends PolyhedronGeometry {

  declare readonly type: string | 'TetrahedronGeometry';

  constructor( radius = 1, detail = 0 ) {

    const vertices = [
      1, 1, 1, 	- 1, - 1, 1, 	- 1, 1, - 1, 	1, - 1, - 1
    ];

    const indices = [
      2, 1, 0, 	0, 3, 2,	1, 3, 0,	2, 3, 1
    ];

    super( vertices, indices, radius, detail );

    ( this as { type: string } ).type = 'TetrahedronGeometry';

    ( this as { parameters: unknown } ).parameters = {
      radius: radius,
      detail: detail
    };

  }

  static override fromJSON( data: { radius?: number; detail?: number } ): TetrahedronGeometry {

    return new TetrahedronGeometry( data.radius, data.detail );

  }

}
