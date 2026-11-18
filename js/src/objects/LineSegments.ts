// A series of lines drawn between pairs of vertices; behaviour-identical to three.js LineSegments.
// Translated from three.js r187 src/objects/LineSegments.js

import { Line } from './Line.ts';
import type { BufferGeometry } from '../core/BufferGeometry.ts';
import type { Object3DEventMap } from '../core/Object3D.ts';
import type { Material } from '../materials/Material.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { warn } from '../utils.ts';

const _start = /*@__PURE__*/ new Vector3();
const _end = /*@__PURE__*/ new Vector3();

export class LineSegments<
  TGeometry extends BufferGeometry = BufferGeometry,
  TMaterial extends Material | Material[] = Material | Material[],
  TEventMap extends Object3DEventMap = Object3DEventMap,
> extends Line<TGeometry, TMaterial, TEventMap> {

  declare readonly isLineSegments: true;

  constructor( geometry?: TGeometry, material?: TMaterial ) {

    super( geometry, material );

    this.isLineSegments = true;

    this.type = 'LineSegments';

  }

  override computeLineDistances(): this {

    const geometry = this.geometry;

    // we assume non-indexed geometry

    if ( geometry.index === null ) {

      const positionAttribute = geometry.attributes.position!;
      const lineDistances: number[] = [];

      for ( let i = 0, l = positionAttribute.count; i < l; i += 2 ) {

        _start.fromBufferAttribute( positionAttribute, i );
        _end.fromBufferAttribute( positionAttribute, i + 1 );

        lineDistances[ i ] = ( i === 0 ) ? 0 : lineDistances[ i - 1 ]!;
        lineDistances[ i + 1 ] = lineDistances[ i ]! + _start.distanceTo( _end );

      }

      geometry.setAttribute( 'lineDistance', new Float32BufferAttribute( lineDistances, 1 ) );

    } else {

      warn( 'LineSegments.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.' );

    }

    return this;

  }

}
