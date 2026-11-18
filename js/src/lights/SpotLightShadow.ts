// Shadow of a SpotLight: a perspective shadow camera that follows the cone; behaviour-identical to three.js SpotLightShadow.
// Translated from three.js r187 src/lights/SpotLightShadow.js

import { PerspectiveCamera } from '../cameras/PerspectiveCamera.ts';
import { RAD2DEG } from '../math/MathUtils.ts';
import type { Light } from './Light.ts';
import { LightShadow } from './LightShadow.ts';
import type { LightShadowJSON } from './LightShadow.ts';

export interface SpotLightShadowJSON extends LightShadowJSON {
  focus?: number;
  aspect?: number;
}

export class SpotLightShadow extends LightShadow<PerspectiveCamera> {

  declare readonly isSpotLightShadow: true;
  declare focus: number;
  declare aspect: number;

  constructor() {

    super( new PerspectiveCamera( 50, 1, 0.5, 500 ) );

    this.isSpotLightShadow = true;

    this.focus = 1;
    this.aspect = 1;

  }

  override updateMatrices( light: Light ): void {

    const camera = this.camera;
    const spot = light as Light & { angle: number; distance: number };

    const fov = RAD2DEG * 2 * spot.angle * this.focus;
    const aspect = ( this.mapSize.width / this.mapSize.height ) * this.aspect;
    const far = spot.distance || camera.far;

    if ( fov !== camera.fov || aspect !== camera.aspect || far !== camera.far ) {

      camera.fov = fov;
      camera.aspect = aspect;
      camera.far = far;
      camera.updateProjectionMatrix();

    }

    super.updateMatrices( light );

  }

  override copy( source: SpotLightShadow ): this {

    super.copy( source );

    this.focus = source.focus;
    this.aspect = source.aspect;

    return this;

  }

  override toJSON(): SpotLightShadowJSON {

    const object = super.toJSON() as SpotLightShadowJSON;

    object.focus = this.focus;
    object.aspect = this.aspect;

    return object;

  }

}
