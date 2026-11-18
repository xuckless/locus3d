// Deprecated wall-clock timer (use Timer); behaviour-identical to three.js Clock.
// Translated from three.js r187 src/core/Clock.js

import { warn } from '../utils.ts';

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface Clock {
  autoStart: boolean;
  startTime: number;
  oldTime: number;
  elapsedTime: number;
  running: boolean;
}

export class Clock {

  constructor( autoStart = true ) {

    this.autoStart = autoStart;

    this.startTime = 0;

    this.oldTime = 0;

    this.elapsedTime = 0;

    this.running = false;

    warn( 'Clock: This module has been deprecated. Please use THREE.Timer instead.' ); // @deprecated, r183

  }

  start(): void {

    this.startTime = performance.now();

    this.oldTime = this.startTime;
    this.elapsedTime = 0;
    this.running = true;

  }

  stop(): void {

    this.getElapsedTime();
    this.running = false;
    this.autoStart = false;

  }

  getElapsedTime(): number {

    this.getDelta();
    return this.elapsedTime;

  }

  getDelta(): number {

    let diff = 0;

    if ( this.autoStart && ! this.running ) {

      this.start();
      return 0;

    }

    if ( this.running ) {

      const newTime = performance.now();

      diff = ( newTime - this.oldTime ) / 1000;
      this.oldTime = newTime;

      this.elapsedTime += diff;

    }

    return diff;

  }

}
