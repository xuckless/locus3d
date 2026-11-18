// 32-bit layer membership mask; behaviour-identical to three.js Layers.
// Translated from three.js r187 src/core/Layers.js

// Merged declaration: the field is typed here (not as a class field) so the constructor controls own-key order.
export interface Layers {
  mask: number;
}

export class Layers {

  constructor() {

    this.mask = 1 | 0;

  }

  set( layer: number ): void {

    this.mask = ( 1 << layer | 0 ) >>> 0;

  }

  enable( layer: number ): void {

    this.mask |= 1 << layer | 0;

  }

  enableAll(): void {

    this.mask = 0xffffffff | 0;

  }

  toggle( layer: number ): void {

    this.mask ^= 1 << layer | 0;

  }

  disable( layer: number ): void {

    this.mask &= ~ ( 1 << layer | 0 );

  }

  disableAll(): void {

    this.mask = 0;

  }

  test( layers: Layers ): boolean {

    return ( this.mask & layers.mask ) !== 0;

  }

  isEnabled( layer: number ): boolean {

    return ( this.mask & ( 1 << layer | 0 ) ) !== 0;

  }

}
