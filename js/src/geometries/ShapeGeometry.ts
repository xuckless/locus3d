// Flat triangulated shapes (outline plus holes) in the XY plane, one material group per shape in an array.
// Translated from three.js r187 src/geometries/ShapeGeometry.js

import { BufferGeometry } from '../core/BufferGeometry.ts';
import type { BufferGeometryJSON } from '../core/BufferGeometry.ts';
import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { Shape } from '../extras/core/Shape.ts';
import { ShapeUtils } from '../extras/ShapeUtils.ts';
import { Vector2 } from '../math/Vector2.ts';

export type ShapeGeometryJSON = BufferGeometryJSON & { shapes: string[] };

export class ShapeGeometry extends BufferGeometry {

  declare readonly type: string | 'ShapeGeometry';
  declare readonly parameters: {
    readonly shapes: Shape | Shape[];
    readonly curveSegments: number;
  };

  constructor( shapes: Shape | Shape[] = new Shape( [ new Vector2( 0, 0.5 ), new Vector2( - 0.5, - 0.5 ), new Vector2( 0.5, - 0.5 ) ] ), curveSegments = 12 ) {

    super();

    ( this as { type: string } ).type = 'ShapeGeometry';

    ( this as { parameters: ShapeGeometry[ 'parameters' ] } ).parameters = {
      shapes: shapes,
      curveSegments: curveSegments
    };

    // buffers

    const indices: number[] = [];
    const vertices: number[] = [];
    const normals: number[] = [];
    const uvs: number[] = [];

    // helper variables

    let groupStart = 0;
    let groupCount = 0;

    // allow single and array values for "shapes" parameter

    if ( Array.isArray( shapes ) === false ) {

      addShape( shapes as Shape );

    } else {

      for ( let i = 0; i < shapes.length; i ++ ) {

        addShape( shapes[ i ]! );

        this.addGroup( groupStart, groupCount, i ); // enables MultiMaterial support

        groupStart += groupCount;
        groupCount = 0;

      }

    }

    // build geometry

    this.setIndex( indices );
    this.setAttribute( 'position', new Float32BufferAttribute( vertices, 3 ) );
    this.setAttribute( 'normal', new Float32BufferAttribute( normals, 3 ) );
    this.setAttribute( 'uv', new Float32BufferAttribute( uvs, 2 ) );

    // helper functions

    function addShape( shape: Shape ): void {

      const indexOffset = vertices.length / 3;
      const points = shape.extractPoints( curveSegments );

      let shapeVertices = points.shape;
      const shapeHoles = points.holes;

      // check direction of vertices

      if ( ShapeUtils.isClockWise( shapeVertices ) === false ) {

        shapeVertices = shapeVertices.reverse();

      }

      for ( let i = 0, l = shapeHoles.length; i < l; i ++ ) {

        const shapeHole = shapeHoles[ i ]!;

        if ( ShapeUtils.isClockWise( shapeHole ) === true ) {

          shapeHoles[ i ] = shapeHole.reverse();

        }

      }

      const faces = ShapeUtils.triangulateShape( shapeVertices, shapeHoles );

      // join vertices of inner and outer paths to a single array

      for ( let i = 0, l = shapeHoles.length; i < l; i ++ ) {

        const shapeHole = shapeHoles[ i ]!;
        shapeVertices = shapeVertices.concat( shapeHole );

      }

      // vertices, normals, uvs

      for ( let i = 0, l = shapeVertices.length; i < l; i ++ ) {

        const vertex = shapeVertices[ i ]!;

        vertices.push( vertex.x, vertex.y, 0 );
        normals.push( 0, 0, 1 );
        uvs.push( vertex.x, vertex.y ); // world uvs

      }

      // indices

      for ( let i = 0, l = faces.length; i < l; i ++ ) {

        const face = faces[ i ]!;

        const a = face[ 0 ]! + indexOffset;
        const b = face[ 1 ]! + indexOffset;
        const c = face[ 2 ]! + indexOffset;

        indices.push( a, b, c );
        groupCount += 3;

      }

    }

  }

  override copy( source: ShapeGeometry ): this {

    super.copy( source );

    ( this as { parameters: ShapeGeometry[ 'parameters' ] } ).parameters = Object.assign( {}, source.parameters );

    return this;

  }

  override toJSON(): ShapeGeometryJSON {

    const data = super.toJSON() as ShapeGeometryJSON;

    const shapes = this.parameters.shapes;

    return toJSON( shapes, data );

  }

  /** `shapes` maps shape uuids to the shapes a loader has already built. */
  static fromJSON( data: { shapes: string[]; curveSegments?: number }, shapes: Record<string, Shape> ): ShapeGeometry {

    const geometryShapes: Shape[] = [];

    for ( let j = 0, jl = data.shapes.length; j < jl; j ++ ) {

      const shape = shapes[ data.shapes[ j ]! ]!;

      geometryShapes.push( shape );

    }

    return new ShapeGeometry( geometryShapes, data.curveSegments );

  }

}

function toJSON( shapes: Shape | Shape[], data: ShapeGeometryJSON ): ShapeGeometryJSON {

  data.shapes = [];

  if ( Array.isArray( shapes ) ) {

    for ( let i = 0, l = shapes.length; i < l; i ++ ) {

      const shape = shapes[ i ]!;

      data.shapes.push( shape.uuid );

    }

  } else {

    data.shapes.push( shapes.uuid );

  }

  return data;

}
