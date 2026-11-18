// Abstract base class of the lights; behaviour-identical to three.js Light.
// Translated from three.js r187 src/lights/Light.js

import { Object3D } from '../core/Object3D.ts';
import type { JSONMeta, Object3DEventMap, Object3DJSON } from '../core/Object3D.ts';
import { Color } from '../math/Color.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import type { LightNodeClassLike } from './LightsInterfaces.ts';

export interface LightJSON extends Object3DJSON {
  color: number;
  intensity: number;
}

export abstract class Light<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {

  declare readonly isLight: true;
  declare color: Color;
  declare intensity: number;
  /** Set on the prototype by registerNode. */
  declare readonly _lightNode: unknown;

  /** Registers the analytic light node class the node renderer builds for this light class. */
  static registerNode<TLight extends Light>( this: { new ( ...args: any[] ): TLight }, lightNodeClass: LightNodeClassLike<TLight> ): void { // eslint-disable-line @typescript-eslint/no-explicit-any

    ( this as unknown as { prototype: { _lightNode: unknown } } ).prototype._lightNode = lightNodeClass;

  }

  constructor( color?: ColorRepresentation, intensity = 1 ) {

    super();

    this.isLight = true;

    this.type = 'Light';

    this.color = new Color( color );

    this.intensity = intensity;

  }

  override copy( source: Light, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.color.copy( source.color );
    this.intensity = source.intensity;

    return this;

  }

  override toJSON( meta?: JSONMeta | string ): LightJSON {

    const data = super.toJSON( meta ) as LightJSON;

    data.object.color = this.color.getHex();
    data.object.intensity = this.intensity;

    return data;

  }

}
