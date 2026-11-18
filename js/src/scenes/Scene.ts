// Scene: the root the renderer draws; behaviour-identical to three.js r187 src/scenes/Scene.js.
import { Object3D, type JSONMeta, type Object3DEventMap, type Object3DJSON } from '../core/Object3D.ts';
import { node } from '../core/object-state.ts';
import { Euler, type EulerTuple } from '../math/Euler.ts';

/* eslint-disable @typescript-eslint/no-explicit-any -- background, environment, fog and overrideMaterial types are later phases */

export interface SceneJSON extends Object3DJSON {
  object: Object3DJSON['object'] & { backgroundRotation: EulerTuple; environmentRotation: EulerTuple };
}

declare const __THREE_DEVTOOLS__: EventTarget | undefined;

export class Scene<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {
  declare readonly isScene: boolean;
  declare background: any;
  declare environment: any;
  declare fog: any;
  declare backgroundBlurriness: number;
  declare backgroundIntensity: number;
  declare backgroundRotation: Euler;
  declare environmentIntensity: number;
  declare environmentRotation: Euler;
  declare overrideMaterial: any;

  constructor() {
    super();
    node(this).kind = 'Scene';
    (this as { isScene: boolean }).isScene = true;
    this.type = 'Scene';
    this.background = null;
    this.environment = null;
    this.fog = null;
    this.backgroundBlurriness = 0;
    this.backgroundIntensity = 1;
    this.backgroundRotation = new Euler();
    this.environmentIntensity = 1;
    this.environmentRotation = new Euler();
    this.overrideMaterial = null;
    if (typeof __THREE_DEVTOOLS__ !== 'undefined') {
      __THREE_DEVTOOLS__.dispatchEvent(new CustomEvent('observe', { detail: this }));
    }
  }

  override copy(source: Scene, recursive?: boolean): this {
    super.copy(source, recursive);
    this.background = source.background !== null ? source.background.clone() : null;
    this.environment = source.environment !== null ? source.environment.clone() : null;
    this.fog = source.fog !== null ? source.fog.clone() : null;
    this.backgroundBlurriness = source.backgroundBlurriness;
    this.backgroundIntensity = source.backgroundIntensity;
    this.backgroundRotation.copy(source.backgroundRotation);
    this.environmentIntensity = source.environmentIntensity;
    this.environmentRotation.copy(source.environmentRotation);
    this.overrideMaterial = source.overrideMaterial !== null ? source.overrideMaterial.clone() : null;
    this.matrixAutoUpdate = source.matrixAutoUpdate;
    return this;
  }

  override toJSON(meta?: JSONMeta | string): SceneJSON {
    const data = super.toJSON(meta) as SceneJSON;
    if (this.fog !== null) data.object.fog = this.fog.toJSON();
    data.object.backgroundBlurriness = this.backgroundBlurriness;
    data.object.backgroundIntensity = this.backgroundIntensity;
    data.object.backgroundRotation = this.backgroundRotation.toArray();
    data.object.environmentIntensity = this.environmentIntensity;
    data.object.environmentRotation = this.environmentRotation.toArray();
    return data;
  }
}
