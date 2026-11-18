// A cone-shaped light from a point towards its target; behaviour-identical to three.js SpotLight.
// Translated from three.js r187 src/lights/SpotLight.js

import { Object3D } from '../core/Object3D.ts';
import type { JSONMeta, Object3DEventMap } from '../core/Object3D.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import type { Texture } from '../textures/Texture.ts';
import { Light } from './Light.ts';
import type { LightJSON } from './Light.ts';
import { SpotLightShadow } from './SpotLightShadow.ts';
import type { SpotLightShadowJSON } from './SpotLightShadow.ts';

export interface SpotLightJSON extends LightJSON {
  distance: number;
  angle: number;
  decay: number;
  penumbra: number;
  target: string;
  map?: string | undefined;
  shadow: SpotLightShadowJSON;
}

export class SpotLight<TEventMap extends Object3DEventMap = Object3DEventMap> extends Light<TEventMap> {

  declare readonly isSpotLight: true;
  declare target: Object3D;
  declare distance: number;
  declare angle: number;
  declare penumbra: number;
  declare decay: number;
  declare map: Texture | null;
  declare shadow: SpotLightShadow;

  constructor( color?: ColorRepresentation, intensity?: number, distance = 0, angle = Math.PI / 3, penumbra = 0, decay = 2 ) {

    super( color, intensity );

    this.isSpotLight = true;

    this.type = 'SpotLight';

    this.position.copy( Object3D.DEFAULT_UP );
    this.updateMatrix();

    this.target = new Object3D();

    this.distance = distance;
    this.angle = angle;
    this.penumbra = penumbra;
    this.decay = decay;

    this.map = null;

    this.shadow = new SpotLightShadow();

  }

  get power(): number {

    // compute the light's luminous power (in lumens) from its intensity (in candela)
    // by convention for a spotlight, luminous power (lm) = π * luminous intensity (cd)
    return this.intensity * Math.PI;

  }

  set power( power: number ) {

    // set the light's intensity (in candela) from the desired luminous power (in lumens)
    this.intensity = power / Math.PI;

  }

  override dispose(): void {

    super.dispose();

    this.shadow.dispose();

  }

  override copy( source: SpotLight, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.distance = source.distance;
    this.angle = source.angle;
    this.penumbra = source.penumbra;
    this.decay = source.decay;

    this.target = source.target.clone();

    this.map = source.map;

    this.shadow = source.shadow.clone();

    return this;

  }

  override toJSON( meta?: JSONMeta | string ): SpotLightJSON {

    const data = super.toJSON( meta ) as SpotLightJSON;

    data.object.distance = this.distance;
    data.object.angle = this.angle;
    data.object.decay = this.decay;
    data.object.penumbra = this.penumbra;

    data.object.target = this.target.uuid;

    if ( this.map && this.map.isTexture ) data.object.map = this.map.toJSON( meta as never ).uuid;

    data.object.shadow = this.shadow.toJSON();

    return data;

  }

}
