// A light above the scene with a gradient from the sky color to the ground color; behaviour-identical to three.js HemisphereLight.
// Translated from three.js r187 src/lights/HemisphereLight.js

import { Object3D } from '../core/Object3D.ts';
import type { JSONMeta, Object3DEventMap } from '../core/Object3D.ts';
import { Color } from '../math/Color.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Light } from './Light.ts';
import type { LightJSON } from './Light.ts';

export interface HemisphereLightJSON extends LightJSON {
  groundColor: number;
}

export class HemisphereLight<TEventMap extends Object3DEventMap = Object3DEventMap> extends Light<TEventMap> {

  declare readonly isHemisphereLight: true;
  declare groundColor: Color;

  constructor( skyColor?: ColorRepresentation, groundColor?: ColorRepresentation, intensity?: number ) {

    super( skyColor, intensity );

    this.isHemisphereLight = true;

    this.type = 'HemisphereLight';

    this.position.copy( Object3D.DEFAULT_UP );
    this.updateMatrix();

    this.groundColor = new Color( groundColor );

  }

  override copy( source: HemisphereLight, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.groundColor.copy( source.groundColor );

    return this;

  }

  override toJSON( meta?: JSONMeta | string ): HemisphereLightJSON {

    const data = super.toJSON( meta ) as HemisphereLightJSON;

    data.object.groundColor = this.groundColor.getHex();

    return data;

  }

}
