// Shadow of a DirectionalLight: an orthographic shadow camera; behaviour-identical to three.js DirectionalLightShadow.
// Translated from three.js r187 src/lights/DirectionalLightShadow.js

import { OrthographicCamera } from '../cameras/OrthographicCamera.ts';
import { LightShadow } from './LightShadow.ts';

export class DirectionalLightShadow extends LightShadow<OrthographicCamera> {

  declare readonly isDirectionalLightShadow: true;

  constructor() {

    super( new OrthographicCamera( - 5, 5, 5, - 5, 0.5, 500 ) );

    this.isDirectionalLightShadow = true;

  }

}
