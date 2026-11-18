// Exponential distance fog; behaviour-identical to three.js FogExp2.
// Translated from three.js r187 src/scenes/FogExp2.js

import { Color } from '../math/Color.ts';
import type { ColorRepresentation } from '../math/Color.ts';

export interface FogExp2JSON {
  type: string;
  name: string;
  color: number;
  density: number;
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface FogExp2 {
  name: string;
  color: Color;
  density: number;
}

export class FogExp2 {

  // `boolean` (not the literal `true`) to match @types/three.
  declare readonly isFogExp2: boolean;

  constructor( color: ColorRepresentation, density = 0.00025 ) {

    this.isFogExp2 = true;

    this.name = '';

    this.color = new Color( color );

    this.density = density;

  }

  clone(): FogExp2 {

    return new FogExp2( this.color, this.density );

  }

  toJSON( /* meta */ ): FogExp2JSON {

    return {
      type: 'FogExp2',
      name: this.name,
      color: this.color.getHex(),
      density: this.density
    };

  }

}
