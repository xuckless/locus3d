// Triangulation of polygons with holes via the vendored earcut; behaviour-identical to three.js Earcut.
// Translated from three.js r187 src/extras/Earcut.js

import earcut from './lib/earcut.ts';

export class Earcut {

  static triangulate( data: number[], holeIndices?: number[], dim = 2 ): number[] {

    return earcut( data, holeIndices, dim );

  }

}
