// A light defined by spherical harmonics coefficients, for image-based ambient lighting; behaviour-identical to three.js LightProbe.
// Translated from three.js r187 src/lights/LightProbe.js

import type { JSONMeta, Object3DEventMap } from '../core/Object3D.ts';
import { SphericalHarmonics3 } from '../math/SphericalHarmonics3.ts';
import { Light } from './Light.ts';
import type { LightJSON } from './Light.ts';

export interface LightProbeJSON extends LightJSON {
  sh: number[];
}

export class LightProbe<TEventMap extends Object3DEventMap = Object3DEventMap> extends Light<TEventMap> {

  declare readonly isLightProbe: true;
  declare sh: SphericalHarmonics3;

  constructor( sh = new SphericalHarmonics3(), intensity = 1 ) {

    super( undefined, intensity );

    this.isLightProbe = true;

    this.type = 'LightProbe';

    this.sh = sh;

  }

  override copy( source: LightProbe ): this {

    super.copy( source );

    this.sh.copy( source.sh );

    return this;

  }

  override toJSON( meta?: JSONMeta | string ): LightProbeJSON {

    const data = super.toJSON( meta ) as LightProbeJSON;

    data.object.sh = this.sh.toArray();

    return data;

  }

}
