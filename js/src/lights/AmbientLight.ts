// A light that illuminates every object equally; behaviour-identical to three.js AmbientLight.
// Translated from three.js r187 src/lights/AmbientLight.js

import type { Object3DEventMap } from '../core/Object3D.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Light } from './Light.ts';

export class AmbientLight<TEventMap extends Object3DEventMap = Object3DEventMap> extends Light<TEventMap> {

  declare readonly isAmbientLight: true;

  constructor( color?: ColorRepresentation, intensity?: number ) {

    super( color, intensity );

    this.isAmbientLight = true;

    this.type = 'AmbientLight';

  }

}
