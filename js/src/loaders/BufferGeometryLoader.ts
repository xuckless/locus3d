// Loads a JSON file (or parses a JSON object) of a BufferGeometry or InstancedBufferGeometry; behaviour-identical to three.js BufferGeometryLoader.
// Translated from three.js r187 src/loaders/BufferGeometryLoader.js

import { Sphere } from '../math/Sphere.ts';
import { BufferAttribute } from '../core/BufferAttribute.ts';
import type { TypedArray } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { FileLoader } from './FileLoader.ts';
import { Loader } from './Loader.ts';
import type { LoadingManager } from './LoadingManager.ts';
import { InstancedBufferGeometry } from '../core/InstancedBufferGeometry.ts';
import { InstancedBufferAttribute } from '../core/InstancedBufferAttribute.ts';
import { InterleavedBufferAttribute } from '../core/InterleavedBufferAttribute.ts';
import { InterleavedBuffer } from '../core/InterleavedBuffer.ts';
import { getTypedArray, error } from '../utils.ts';
import type { BufferGeometryLoaderJSON } from './LoaderInterfaces.ts';

export class BufferGeometryLoader extends Loader<InstancedBufferGeometry | BufferGeometry> {

  constructor( manager?: LoadingManager ) {

    super( manager );

  }

  override load( url: string, onLoad: ( data: InstancedBufferGeometry | BufferGeometry ) => void, onProgress?: ( event: ProgressEvent ) => void, onError?: ( err: unknown ) => void ): void {

    const scope = this;

    const loader = new FileLoader<string>( scope.manager );
    loader.setPriority( scope.priority );
    loader.setCache( scope.cache );
    loader.setPath( scope.path );
    loader.setRequestHeader( scope.requestHeader );
    loader.setWithCredentials( scope.withCredentials );
    loader.load( url, function ( text ) {

      try {

        onLoad( scope.parse( JSON.parse( text ) ) );

      } catch ( e ) {

        if ( onError ) {

          onError( e );

        } else {

          error( e );

        }

        scope.manager.itemError( url );

      }

    }, onProgress, onError );

  }

  /** Parses a BufferGeometry or InstancedBufferGeometry JSON object (what `BufferGeometry.toJSON` produces). */
  override parse( json: unknown ): InstancedBufferGeometry | BufferGeometry {

    const data = json as BufferGeometryLoaderJSON;

    const interleavedBufferMap: Record<string, InterleavedBuffer> = {};
    const arrayBufferMap: Record<string, ArrayBuffer> = {};

    function getInterleavedBuffer( json: BufferGeometryLoaderJSON[ 'data' ], uuid: string ): InterleavedBuffer {

      if ( interleavedBufferMap[ uuid ] !== undefined ) return interleavedBufferMap[ uuid ];

      const interleavedBuffers = json.interleavedBuffers!;
      const interleavedBuffer = interleavedBuffers[ uuid ]!;

      const buffer = getArrayBuffer( json, interleavedBuffer.buffer );

      const array = getTypedArray( interleavedBuffer.type, buffer ) as TypedArray;
      const ib = new InterleavedBuffer( array, interleavedBuffer.stride );
      ib.uuid = interleavedBuffer.uuid;
      if ( interleavedBuffer.usage !== undefined ) ib.setUsage( interleavedBuffer.usage );

      interleavedBufferMap[ uuid ] = ib;

      return ib;

    }

    function getArrayBuffer( json: BufferGeometryLoaderJSON[ 'data' ], uuid: string ): ArrayBuffer {

      if ( arrayBufferMap[ uuid ] !== undefined ) return arrayBufferMap[ uuid ];

      const arrayBuffers = json.arrayBuffers!;
      const arrayBuffer = arrayBuffers[ uuid ]!;

      const ab = new Uint32Array( arrayBuffer ).buffer as ArrayBuffer;

      arrayBufferMap[ uuid ] = ab;

      return ab;

    }

    const geometry = data.isInstancedBufferGeometry ? new InstancedBufferGeometry() : new BufferGeometry();

    const index = data.data.index;

    if ( index !== undefined ) {

      const typedArray = getTypedArray( index.type, index.array ) as TypedArray;
      geometry.setIndex( new BufferAttribute( typedArray, 1 ) );

    }

    const attributes = data.data.attributes;

    for ( const key in attributes ) {

      const attribute = attributes[ key ]!;
      let bufferAttribute: BufferAttribute | InterleavedBufferAttribute;

      if ( attribute.isInterleavedBufferAttribute ) {

        const interleavedBuffer = getInterleavedBuffer( data.data, attribute.data );
        bufferAttribute = new InterleavedBufferAttribute( interleavedBuffer, attribute.itemSize, attribute.offset, attribute.normalized );

      } else {

        const typedArray = getTypedArray( attribute.type, attribute.array ) as TypedArray;
        const bufferAttributeConstr = attribute.isInstancedBufferAttribute ? InstancedBufferAttribute : BufferAttribute;
        bufferAttribute = new bufferAttributeConstr( typedArray, attribute.itemSize, attribute.normalized );

      }

      if ( attribute.name !== undefined ) bufferAttribute.name = attribute.name;
      if ( attribute.usage !== undefined ) ( bufferAttribute as BufferAttribute ).setUsage( attribute.usage );
      if ( attribute.gpuType !== undefined ) ( bufferAttribute as BufferAttribute ).gpuType = attribute.gpuType;

      geometry.setAttribute( key, bufferAttribute );

    }

    const morphAttributes = data.data.morphAttributes;

    if ( morphAttributes ) {

      for ( const key in morphAttributes ) {

        const attributeArray = morphAttributes[ key ]!;

        const array: ( BufferAttribute | InterleavedBufferAttribute )[] = [];

        for ( let i = 0, il = attributeArray.length; i < il; i ++ ) {

          const attribute = attributeArray[ i ]!;
          let bufferAttribute: BufferAttribute | InterleavedBufferAttribute;

          if ( attribute.isInterleavedBufferAttribute ) {

            const interleavedBuffer = getInterleavedBuffer( data.data, attribute.data );
            bufferAttribute = new InterleavedBufferAttribute( interleavedBuffer, attribute.itemSize, attribute.offset, attribute.normalized );

          } else {

            const typedArray = getTypedArray( attribute.type, attribute.array ) as TypedArray;
            bufferAttribute = new BufferAttribute( typedArray, attribute.itemSize, attribute.normalized );

          }

          if ( attribute.name !== undefined ) bufferAttribute.name = attribute.name;
          if ( attribute.usage !== undefined ) ( bufferAttribute as BufferAttribute ).setUsage( attribute.usage );
          if ( attribute.gpuType !== undefined ) ( bufferAttribute as BufferAttribute ).gpuType = attribute.gpuType;

          array.push( bufferAttribute );

        }

        geometry.morphAttributes[ key ] = array;

      }

    }

    const morphTargetsRelative = data.data.morphTargetsRelative;

    if ( morphTargetsRelative ) {

      geometry.morphTargetsRelative = true;

    }

    const groups = data.data.groups || data.data.drawcalls || data.data.offsets;

    if ( groups !== undefined ) {

      for ( let i = 0, n = groups.length; i !== n; ++ i ) {

        const group = groups[ i ]!;

        geometry.addGroup( group.start, group.count, group.materialIndex );

      }

    }

    const boundingSphere = data.data.boundingSphere;

    if ( boundingSphere !== undefined ) {

      geometry.boundingSphere = new Sphere().fromJSON( boundingSphere );

    }

    if ( data.name ) geometry.name = data.name;
    if ( data.userData ) geometry.userData = data.userData;

    return geometry;

  }

}
