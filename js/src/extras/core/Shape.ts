// A 2D shape (outline path) with holes; behaviour-identical to three.js Shape.
// Translated from three.js r187 src/extras/core/Shape.js

import { Path } from './Path.ts';
import type { PathJSON } from './Path.ts';
import type { Vector2 } from '../../math/Vector2.ts';
import { generateUUID } from '../../math/MathUtils.ts';

export interface ShapeJSON extends PathJSON {
  uuid: string;
  holes: PathJSON[];
}

export class Shape extends Path {

  declare readonly type: string | 'Shape';
  declare uuid: string;
  declare holes: Path[];

  constructor( points?: Vector2[] ) {

    super( points );

    this.uuid = generateUUID();

    this.type = 'Shape';

    this.holes = [];

  }

  getPointsHoles( divisions: number ): Vector2[][] {

    const holesPts: Vector2[][] = [];

    for ( let i = 0, l = this.holes.length; i < l; i ++ ) {

      holesPts[ i ] = this.holes[ i ]!.getPoints( divisions );

    }

    return holesPts;

  }

  // get points of shape and holes (keypoints based on segments parameter)

  extractPoints( divisions: number ): { shape: Vector2[]; holes: Vector2[][] } {

    return {

      shape: this.getPoints( divisions ),
      holes: this.getPointsHoles( divisions )

    };

  }

  override copy( source: Shape ): this {

    super.copy( source );

    this.holes = [];

    for ( let i = 0, l = source.holes.length; i < l; i ++ ) {

      const hole = source.holes[ i ]!;

      this.holes.push( hole.clone() );

    }

    return this;

  }

  override toJSON(): ShapeJSON {

    const data = super.toJSON() as ShapeJSON;

    data.uuid = this.uuid;
    data.holes = [];

    for ( let i = 0, l = this.holes.length; i < l; i ++ ) {

      const hole = this.holes[ i ]!;
      data.holes.push( hole.toJSON() );

    }

    return data;

  }

  override fromJSON( json: ShapeJSON ): this {

    super.fromJSON( json );

    this.uuid = json.uuid;
    this.holes = [];

    for ( let i = 0, l = json.holes.length; i < l; i ++ ) {

      const hole = json.holes[ i ]!;
      this.holes.push( new Path().fromJSON( hole ) );

    }

    return this;

  }

}
