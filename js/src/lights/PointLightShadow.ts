// Shadow of a PointLight: a 90 degree perspective shadow camera; behaviour-identical to three.js PointLightShadow.
// Translated from three.js r187 src/lights/PointLightShadow.js

import { PerspectiveCamera } from '../cameras/PerspectiveCamera.ts';
import { LightShadow } from './LightShadow.ts';

export class PointLightShadow extends LightShadow<PerspectiveCamera> {

  declare readonly isPointLightShadow: true;

  constructor() {

    super( new PerspectiveCamera( 90, 1, 0.5, 500 ) );

    this.isPointLightShadow = true;

  }

}
