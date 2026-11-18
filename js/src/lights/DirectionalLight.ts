// A light emitting along the direction from its position to its target; behaviour-identical to three.js DirectionalLight.
// Translated from three.js r187 src/lights/DirectionalLight.js

import { Object3D } from '../core/Object3D.ts';
import type { JSONMeta, Object3DEventMap } from '../core/Object3D.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { DirectionalLightShadow } from './DirectionalLightShadow.ts';
import { Light } from './Light.ts';
import type { LightJSON } from './Light.ts';
import type { LightShadowJSON } from './LightShadow.ts';

export interface DirectionalLightJSON extends LightJSON {
  shadow: LightShadowJSON;
  target: string;
}

export class DirectionalLight<TEventMap extends Object3DEventMap = Object3DEventMap> extends Light<TEventMap> {

  declare readonly isDirectionalLight: true;
  declare target: Object3D;
  declare shadow: DirectionalLightShadow;

  constructor( color?: ColorRepresentation, intensity?: number ) {

    super( color, intensity );

    this.isDirectionalLight = true;

    this.type = 'DirectionalLight';

    this.position.copy( Object3D.DEFAULT_UP );
    this.updateMatrix();

    this.target = new Object3D();

    this.shadow = new DirectionalLightShadow();

  }

  override dispose(): void {

    super.dispose();

    this.shadow.dispose();

  }

  override copy( source: DirectionalLight ): this {

    super.copy( source );

    this.target = source.target.clone();
    this.shadow = source.shadow.clone();

    return this;

  }

  override toJSON( meta?: JSONMeta | string ): DirectionalLightJSON {

    const data = super.toJSON( meta ) as DirectionalLightJSON;

    data.object.shadow = this.shadow.toJSON();
    data.object.target = this.target.uuid;

    return data;

  }

}
