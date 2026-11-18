// Wrapper holding a shader uniform's value (cloned with `clone()` when the value can be); behaviour-identical to three.js Uniform.
// Translated from three.js r187 src/core/Uniform.js

// Merged declaration: the field is typed here (not as a class field) so the constructor controls own-key order.
export interface Uniform<T = any> {
  value: T;
}

export class Uniform<T = any> {

  constructor( value: T ) {

    this.value = value;

  }

  clone(): Uniform<T> {

    return new Uniform( ( this.value as any ).clone === undefined ? this.value : ( this.value as any ).clone() );

  }

}
