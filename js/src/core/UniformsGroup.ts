// Named, ordered list of uniforms uploaded together as one uniform buffer; behaviour-identical to three.js UniformsGroup.
// Translated from three.js r187 src/core/UniformsGroup.js

import { EventDispatcher } from './EventDispatcher.ts';
import { StaticDrawUsage } from '../constants.ts';
import type { Usage } from '../constants.ts';
import type { Uniform } from './Uniform.ts';

let _id = 0;

export interface UniformsGroupEventMap {
  dispose: {};
}

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface UniformsGroup<TEventMap extends UniformsGroupEventMap = UniformsGroupEventMap> {
  readonly id: number;
  name: string;
  usage: Usage;
  uniforms: Array<Uniform | Uniform[]>;
}

export class UniformsGroup<TEventMap extends UniformsGroupEventMap = UniformsGroupEventMap> extends EventDispatcher<TEventMap> {

  declare readonly isUniformsGroup: true;

  constructor() {

    super();

    this.isUniformsGroup = true;

    Object.defineProperty( this, 'id', { value: _id ++ } );

    this.name = '';

    this.usage = StaticDrawUsage;
    this.uniforms = [];

  }

  add( uniform: Uniform | Uniform[] ): this {

    this.uniforms.push( uniform );

    return this;

  }

  remove( uniform: Uniform | Uniform[] ): this {

    const index = this.uniforms.indexOf( uniform );

    if ( index !== - 1 ) this.uniforms.splice( index, 1 );

    return this;

  }

  setName( name: string ): this {

    this.name = name;

    return this;

  }

  setUsage( value: Usage ): this {

    this.usage = value;

    return this;

  }

  dispose(): void {

    ( this as EventDispatcher<UniformsGroupEventMap> ).dispatchEvent( { type: 'dispose' } );

  }

  copy( source: UniformsGroup ): this {

    this.name = source.name;
    this.usage = source.usage;

    const uniformsSource = source.uniforms;

    this.uniforms.length = 0;

    for ( let i = 0, l = uniformsSource.length; i < l; i ++ ) {

      const uniform = uniformsSource[ i ]!;

      if ( Array.isArray( uniform ) ) {

        this.uniforms.push( uniform.map( ( u ) => u.clone() ) );

      } else {

        this.uniforms.push( uniform.clone() );

      }

    }

    return this;

  }

  clone(): UniformsGroup {

    return new ( this.constructor as new () => this )().copy( this );

  }

}
