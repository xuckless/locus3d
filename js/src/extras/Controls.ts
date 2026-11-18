// Abstract base class for camera/object controls; behaviour-identical to three.js Controls.
// Translated from three.js r187 src/extras/Controls.js

import { EventDispatcher } from '../core/EventDispatcher.ts';
import type { ControlsObjectLike } from './ExtrasInterfaces.ts';

export interface ControlsEventMap {}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Controls<TEventMap extends ControlsEventMap = ControlsEventMap, TObject extends ControlsObjectLike = ControlsObjectLike> {
  object: TObject;
  domElement: HTMLElement | SVGElement | null;
  enabled: boolean;
  state: number;
  keys: Record<string, string>;
  mouseButtons: { LEFT: number | null; MIDDLE: number | null; RIGHT: number | null };
  touches: { ONE: number | null; TWO: number | null };
}

export abstract class Controls<TEventMap extends ControlsEventMap = ControlsEventMap, TObject extends ControlsObjectLike = ControlsObjectLike> extends EventDispatcher<TEventMap> {

  constructor( object: TObject, domElement: HTMLElement | SVGElement | null = null ) {

    super();

    this.object = object;

    this.domElement = domElement;

    this.enabled = true;

    this.state = - 1;

    this.keys = {};

    this.mouseButtons = { LEFT: null, MIDDLE: null, RIGHT: null };

    this.touches = { ONE: null, TWO: null };

  }

  connect( element: HTMLElement | SVGElement ): void {

    if ( this.domElement !== null ) this.disconnect();

    this.domElement = element;

  }

  disconnect(): void {}

  dispose(): void {}

  // three's update() declares no parameters (arity 0); subclasses receive a delta.
  update( ..._args: [ delta: number ] ): void {}

}
