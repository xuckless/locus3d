// Frame timer with timescale and page-visibility handling; behaviour-identical to three.js Timer.
// Translated from three.js r187 src/core/Timer.js

import type { TimerDocumentLike } from './CoreInterfaces.ts';

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Timer {
  _previousTime: number;
  _currentTime: number;
  _startTime: number;
  _delta: number;
  _elapsed: number;
  _timescale: number;
  _document: TimerDocumentLike | null;
  _pageVisibilityHandler: ( () => void ) | null;
}

export class Timer {

  constructor() {

    this._previousTime = 0;
    this._currentTime = 0;
    this._startTime = performance.now();

    this._delta = 0;
    this._elapsed = 0;

    this._timescale = 1;

    this._document = null;
    this._pageVisibilityHandler = null;

  }

  connect( document: TimerDocumentLike ): void {

    this._document = document;

    // use Page Visibility API to avoid large time delta values

    if ( document.hidden !== undefined ) {

      this._pageVisibilityHandler = handleVisibilityChange.bind( this );

      document.addEventListener( 'visibilitychange', this._pageVisibilityHandler, false );

    }

  }

  disconnect(): void {

    if ( this._pageVisibilityHandler !== null ) {

      this._document!.removeEventListener( 'visibilitychange', this._pageVisibilityHandler );
      this._pageVisibilityHandler = null;

    }

    this._document = null;

  }

  getDelta(): number {

    return this._delta / 1000;

  }

  getElapsed(): number {

    return this._elapsed / 1000;

  }

  getTimescale(): number {

    return this._timescale;

  }

  setTimescale( timescale: number ): this {

    this._timescale = timescale;

    return this;

  }

  reset(): this {

    this._currentTime = performance.now() - this._startTime;

    return this;

  }

  dispose(): void {

    this.disconnect();

  }

  update( timestamp?: number ): this {

    if ( this._pageVisibilityHandler !== null && this._document!.hidden === true ) {

      this._delta = 0;

    } else {

      this._previousTime = this._currentTime;
      this._currentTime = ( timestamp !== undefined ? timestamp : performance.now() ) - this._startTime;

      this._delta = ( this._currentTime - this._previousTime ) * this._timescale;
      this._elapsed += this._delta; // _elapsed is the accumulation of all previous deltas

    }

    return this;

  }

}

function handleVisibilityChange( this: Timer ): void {

  if ( this._document!.hidden === false ) this.reset();

}
