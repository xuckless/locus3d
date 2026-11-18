// Linear distance fog; behaviour-identical to three.js Fog.
// Translated from three.js r187 src/scenes/Fog.js

import { Color } from '../math/Color.ts';
import type { ColorRepresentation } from '../math/Color.ts';

export interface FogJSON {
  type: string;
  name: string;
  color: number;
  near: number;
  far: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Fog {
  name: string;
  color: Color;
  near: number;
  far: number;
}

export class Fog {

  // `boolean` (not the literal `true`) to match @types/three.
  declare readonly isFog: boolean;

  constructor( color: ColorRepresentation, near = 1, far = 1000 ) {

    this.isFog = true;

    this.name = '';

    this.color = new Color( color );

    this.near = near;

    this.far = far;

  }

  clone(): Fog {

    return new Fog( this.color, this.near, this.far );

  }

  toJSON( /* meta */ ): FogJSON {

    return {
      type: 'Fog',
      name: this.name,
      color: this.color.getHex(),
      near: this.near,
      far: this.far
    };

  }

}
