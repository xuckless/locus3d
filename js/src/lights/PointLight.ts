// A light emitting in all directions from a point; behaviour-identical to three.js PointLight.
// Translated from three.js r187 src/lights/PointLight.js

import type { JSONMeta, Object3DEventMap } from '../core/Object3D.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Light } from './Light.ts';
import type { LightJSON } from './Light.ts';
import type { LightShadowJSON } from './LightShadow.ts';
import { PointLightShadow } from './PointLightShadow.ts';

export interface PointLightJSON extends LightJSON {
  distance: number;
  decay: number;
  shadow: LightShadowJSON;
}

export class PointLight<TEventMap extends Object3DEventMap = Object3DEventMap> extends Light<TEventMap> {

  declare readonly isPointLight: true;
  declare distance: number;
  declare decay: number;
  declare shadow: PointLightShadow;

  constructor( color?: ColorRepresentation, intensity?: number, distance = 0, decay = 2 ) {

    super( color, intensity );

    this.isPointLight = true;

    this.type = 'PointLight';

    this.distance = distance;
    this.decay = decay;

    this.shadow = new PointLightShadow();

  }

  get power(): number {

    // compute the light's luminous power (in lumens) from its intensity (in candela)
    // for an isotropic light source, luminous power (lm) = 4 π luminous intensity (cd)
    return this.intensity * 4 * Math.PI;

  }

  set power( power: number ) {

    // set the light's intensity (in candela) from the desired luminous power (in lumens)
    this.intensity = power / ( 4 * Math.PI );

  }

  override dispose(): void {

    super.dispose();

    this.shadow.dispose();

  }

  override copy( source: PointLight, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.distance = source.distance;
    this.decay = source.decay;

    this.shadow = source.shadow.clone();

    return this;

  }

  override toJSON( meta?: JSONMeta | string ): PointLightJSON {

    const data = super.toJSON( meta ) as PointLightJSON;

    data.object.distance = this.distance;
    data.object.decay = this.decay;
    data.object.shadow = this.shadow.toJSON();

    return data;

  }

}
