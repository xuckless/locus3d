// Helpers to clone and merge uniform dictionaries and uniform groups; behaviour-identical to three.js UniformsUtils.
// Translated from three.js r187 src/renderers/shaders/UniformsUtils.js

import { ColorManagement } from '../../math/ColorManagement.ts';
import { warn } from '../../utils.ts';
import type { UniformsGroup } from '../../core/UniformsGroup.ts';
import type { IUniform, UnlitRendererLike } from './ShadersInterfaces.ts';

/**
 * Clones the given uniform dictionary.
 */
export function cloneUniforms<T extends { [ uniform: string ]: IUniform }>( src: T ): T {

  const dst: Record<string, Record<string, any>> = {};

  for ( const u in src ) {

    dst[ u ] = {};

    for ( const p in src[ u ] ) {

      const property = ( src[ u ] as Record<string, any> )[ p ];

      if ( isThreeObject( property ) ) {

        if ( property.isRenderTargetTexture ) {

          warn( 'UniformsUtils: Textures of render targets cannot be cloned via cloneUniforms() or mergeUniforms().' );
          dst[ u ]![ p ] = null;

        } else {

          dst[ u ]![ p ] = property.clone();

        }

      } else if ( Array.isArray( property ) ) {

        if ( isThreeObject( property[ 0 ] ) ) {

          const clonedProperty = [];

          for ( let i = 0, l = property.length; i < l; i ++ ) {

            clonedProperty[ i ] = property[ i ].clone();

          }

          dst[ u ]![ p ] = clonedProperty;

        } else {

          dst[ u ]![ p ] = property.slice();

        }

      } else {

        dst[ u ]![ p ] = property;

      }

    }

  }

  return dst as T;

}

/**
 * Merges the given uniform dictionaries into one (later entries win), cloning every uniform.
 */
export function mergeUniforms( uniforms: Array<{ [ uniform: string ]: IUniform }> ): { [ uniform: string ]: IUniform } {

  const merged: { [ uniform: string ]: IUniform } = {};

  for ( let u = 0; u < uniforms.length; u ++ ) {

    const tmp = cloneUniforms( uniforms[ u ]! );

    for ( const p in tmp ) {

      merged[ p ] = tmp[ p ]!;

    }

  }

  return merged;

}

function isThreeObject( property: any ): boolean {

  return ( property && ( property.isColor ||
    property.isMatrix3 || property.isMatrix4 ||
    property.isVector2 || property.isVector3 || property.isVector4 ||
    property.isTexture || property.isQuaternion ) );

}

/**
 * Clones the given uniforms groups.
 */
export function cloneUniformsGroups( src: UniformsGroup[] ): UniformsGroup[] {

  const dst = [];

  for ( let u = 0; u < src.length; u ++ ) {

    dst.push( src[ u ]!.clone() );

  }

  return dst;

}

/**
 * Returns the color space of unlit (non-color-managed) uniform colors for what the renderer is currently drawing to.
 */
export function getUnlitUniformColorSpace( renderer: UnlitRendererLike ): string {

  const currentRenderTarget = renderer.getRenderTarget();

  if ( currentRenderTarget === null ) {

    // https://github.com/mrdoob/three.js/pull/23937#issuecomment-1111067398

    return renderer.outputColorSpace;

  }

  // https://github.com/mrdoob/three.js/issues/27868

  if ( currentRenderTarget.isXRRenderTarget === true ) {

    return currentRenderTarget.texture.colorSpace;

  }

  return ColorManagement.workingColorSpace;

}

// Legacy

const UniformsUtils = { clone: cloneUniforms, merge: mergeUniforms };

export { UniformsUtils };
