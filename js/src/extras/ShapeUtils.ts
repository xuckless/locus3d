// Contour area, winding and triangulation helpers; behaviour-identical to three.js ShapeUtils.
// Translated from three.js r187 src/extras/ShapeUtils.js

import { Earcut } from './Earcut.ts';
import type { ContourPointLike } from './ExtrasInterfaces.ts';

export class ShapeUtils {

  static area( contour: readonly ContourPointLike[] ): number {

    const n = contour.length;
    let a = 0.0;

    for ( let p = n - 1, q = 0; q < n; p = q ++ ) {

      a += contour[ p ]!.x * contour[ q ]!.y - contour[ q ]!.x * contour[ p ]!.y;

    }

    return a * 0.5;

  }

  static isClockWise( pts: readonly ContourPointLike[] ): boolean {

    return ShapeUtils.area( pts ) < 0;

  }

  static triangulateShape( contour: ContourPointLike[], holes: ContourPointLike[][] ): number[][] {

    const vertices: number[] = []; // flat array of vertices like [ x0,y0, x1,y1, x2,y2, ... ]
    const holeIndices: number[] = []; // array of hole indices
    const faces: number[][] = []; // final array of vertex indices like [ [ a,b,d ], [ b,c,d ] ]

    removeDupEndPts( contour );
    addContour( vertices, contour );

    //

    let holeIndex = contour.length;

    holes.forEach( removeDupEndPts );

    for ( let i = 0; i < holes.length; i ++ ) {

      holeIndices.push( holeIndex );
      holeIndex += holes[ i ]!.length;
      addContour( vertices, holes[ i ]! );

    }

    //

    const triangles = Earcut.triangulate( vertices, holeIndices );

    //

    for ( let i = 0; i < triangles.length; i += 3 ) {

      faces.push( triangles.slice( i, i + 3 ) );

    }

    return faces;

  }

}

function removeDupEndPts( points: ContourPointLike[] ): void {

  const l = points.length;

  if ( l > 2 && points[ l - 1 ]!.equals( points[ 0 ]! ) ) {

    points.pop();

  }

}

function addContour( vertices: number[], contour: ContourPointLike[] ): void {

  for ( let i = 0; i < contour.length; i ++ ) {

    vertices.push( contour[ i ]!.x );
    vertices.push( contour[ i ]!.y );

  }

}
