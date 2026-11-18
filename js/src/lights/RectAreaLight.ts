// A rectangular light emitting uniformly across its face; behaviour-identical to three.js RectAreaLight.
// Translated from three.js r187 src/lights/RectAreaLight.js

import type { JSONMeta, Object3DEventMap } from '../core/Object3D.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Light } from './Light.ts';
import type { LightJSON } from './Light.ts';

export class RectAreaLight<TEventMap extends Object3DEventMap = Object3DEventMap> extends Light<TEventMap> {

  declare readonly isRectAreaLight: true;
  declare width: number;
  declare height: number;

  constructor( color?: ColorRepresentation, intensity?: number, width = 10, height = 10 ) {

    super( color, intensity );

    this.isRectAreaLight = true;

    this.type = 'RectAreaLight';

    this.width = width;
    this.height = height;

  }

  get power(): number {

    // compute the light's luminous power (in lumens) from its intensity (in nits)
    return this.intensity * this.width * this.height * Math.PI;

  }

  set power( power: number ) {

    // set the light's intensity (in nits) from the desired luminous power (in lumens)
    this.intensity = power / ( this.width * this.height * Math.PI );

  }

  override copy( source: RectAreaLight ): this {

    super.copy( source );

    this.width = source.width;
    this.height = source.height;

    return this;

  }

  override toJSON( meta?: JSONMeta | string ): LightJSON {

    const data = super.toJSON( meta ) as LightJSON;

    data.object.width = this.width;
    data.object.height = this.height;

    return data;

  }

}
