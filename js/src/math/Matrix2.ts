// 2x2 matrix, column-major elements; behaviour-identical to three.js Matrix2.
// Translated from three.js r187 src/math/Matrix2.js

export type Matrix2Tuple = [n11: number, n12: number, n21: number, n22: number];

// Merged declaration: typed here (not as class fields) so subclasses may redefine them as accessors.
export interface Matrix2 {
  elements: Matrix2Tuple;
  readonly isMatrix2: true;
}

export class Matrix2 {

  static {

    ( this.prototype as { isMatrix2: boolean } ).isMatrix2 = true;

  }

  constructor();
  constructor( n11: number, n12: number, n21: number, n22: number );
  constructor( n11?: number, n12?: number, n21?: number, n22?: number ) {

    this.elements = [
      1, 0,
      0, 1,
    ];

    if ( n11 !== undefined ) {

      this.set( n11, n12!, n21!, n22! );

    }

  }

  identity() {

    this.set(
      1, 0,
      0, 1,
    );

    return this;

  }

  fromArray( array: ArrayLike<number>, offset = 0 ) {

    for ( let i = 0; i < 4; i ++ ) {

      this.elements[ i ] = array[ i + offset ]!;

    }

    return this;

  }

  set( n11: number, n12: number, n21: number, n22: number ) {

    const te = this.elements;

    te[ 0 ] = n11; te[ 2 ] = n12;
    te[ 1 ] = n21; te[ 3 ] = n22;

    return this;

  }

}
