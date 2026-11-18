// Event dispatch mixin base class for custom objects; behaviour-identical to three.js EventDispatcher.
// Translated from three.js r187 src/core/EventDispatcher.js

/** The minimal basic Event that can be dispatched by an EventDispatcher. */
export interface BaseEvent<TEventType extends string = string> {
  readonly type: TEventType;
}

/** The minimal expected contract of a fired Event that was dispatched by an EventDispatcher. */
export interface Event<TEventType extends string = string, TTarget = unknown> {
  readonly type: TEventType;
  readonly target: TTarget;
}

export type EventListener<TEventData, TEventType extends string, TTarget> = (
  event: TEventData & Event<TEventType, TTarget>,
) => void;

// Merged declaration: `_listeners` is created lazily by addEventListener, so it must not be a class field.
export interface EventDispatcher<TEventMap extends {} = {}> {
  _listeners?: Record<string, Array<( event: any ) => void>> | undefined;
}

export class EventDispatcher<TEventMap extends {} = {}> {

  addEventListener<T extends Extract<keyof TEventMap, string>>( type: T, listener: EventListener<TEventMap[ T ], T, this> ): void {

    if ( this._listeners === undefined ) this._listeners = {};

    const listeners = this._listeners;

    if ( listeners[ type ] === undefined ) {

      listeners[ type ] = [];

    }

    if ( listeners[ type ]!.indexOf( listener ) === - 1 ) {

      listeners[ type ]!.push( listener );

    }

  }

  hasEventListener<T extends Extract<keyof TEventMap, string>>( type: T, listener: EventListener<TEventMap[ T ], T, this> ): boolean {

    const listeners = this._listeners;

    if ( listeners === undefined ) return false;

    return listeners[ type ] !== undefined && listeners[ type ]!.indexOf( listener ) !== - 1;

  }

  removeEventListener<T extends Extract<keyof TEventMap, string>>( type: T, listener: EventListener<TEventMap[ T ], T, this> ): void {

    const listeners = this._listeners;

    if ( listeners === undefined ) return;

    const listenerArray = listeners[ type ];

    if ( listenerArray !== undefined ) {

      const index = listenerArray.indexOf( listener );

      if ( index !== - 1 ) {

        listenerArray.splice( index, 1 );

      }

    }

  }

  dispatchEvent<T extends Extract<keyof TEventMap, string>>( event: BaseEvent<T> & TEventMap[ T ] ): void {

    const listeners = this._listeners;

    if ( listeners === undefined ) return;

    const listenerArray = listeners[ event.type ];

    if ( listenerArray !== undefined ) {

      ( event as unknown as { target: unknown } ).target = this;

      // Make a copy, in case listeners are removed while iterating.
      const array = listenerArray.slice( 0 );

      for ( let i = 0, l = array.length; i < l; i ++ ) {

        array[ i ]!.call( this, event );

      }

      ( event as unknown as { target: unknown } ).target = null;

    }

  }

}
