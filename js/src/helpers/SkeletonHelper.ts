// A line per bone-to-parent connection of a skeleton; behaviour-identical to three.js SkeletonHelper.
// Translated from three.js r187 src/helpers/SkeletonHelper.js
//
// locus3d: the body of the updateMatrixWorld override (bone positions into the geometry) is `updateSkeletonHelperPositions`, which
// core/update-hooks.ts runs for deferred renders, where updateMatrixWorld is never called on main.

import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import type { Object3D } from '../core/Object3D.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import { Color } from '../math/Color.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Vector3 } from '../math/Vector3.ts';
import type { Bone } from '../objects/Bone.ts';
import { LineSegments } from '../objects/LineSegments.ts';
import { registerUpdateHook } from '../core/update-hooks.ts';

const _vector = /*@__PURE__*/ new Vector3();
const _boneMatrix = /*@__PURE__*/ new Matrix4();
const _matrixWorldInv = /*@__PURE__*/ new Matrix4();

/** The part of SkeletonHelper.updateMatrixWorld before its call to super. */
const updateSkeletonHelperPositions = ( helper: SkeletonHelper ): void => {

  const bones = helper.bones;

  const geometry = helper.geometry;
  const position = geometry.getAttribute( 'position' ) as Float32BufferAttribute;

  _matrixWorldInv.copy( helper.root.matrixWorld ).invert();

  for ( let i = 0, j = 0; i < bones.length; i ++ ) {

    const bone = bones[ i ]!;

    if ( bone.parent && ( bone.parent as Bone ).isBone ) {

      _boneMatrix.multiplyMatrices( _matrixWorldInv, bone.matrixWorld );
      _vector.setFromMatrixPosition( _boneMatrix );
      position.setXYZ( j, _vector.x, _vector.y, _vector.z );

      _boneMatrix.multiplyMatrices( _matrixWorldInv, bone.parent.matrixWorld );
      _vector.setFromMatrixPosition( _boneMatrix );
      position.setXYZ( j + 1, _vector.x, _vector.y, _vector.z );

      j += 2;

    }

  }

  geometry.getAttribute( 'position' ).needsUpdate = true;

};

export class SkeletonHelper extends LineSegments {

  /** Declared as `boolean` by @types/three; always true here. */
  declare readonly isSkeletonHelper: boolean;
  /** The object the skeleton's bones were collected from (its matrixWorld is the helper's matrix). */
  declare root: Object3D;
  /** The list of bones that the helper visualizes. */
  declare bones: Bone[];

  constructor( object: Object3D ) {

    const bones = getBoneList( object );

    const geometry = new BufferGeometry();

    const vertices: number[] = [];
    const colors: number[] = [];

    for ( let i = 0; i < bones.length; i ++ ) {

      const bone = bones[ i ]!;

      if ( bone.parent && ( bone.parent as Bone ).isBone ) {

        vertices.push( 0, 0, 0 );
        vertices.push( 0, 0, 0 );
        colors.push( 0, 0, 0 );
        colors.push( 0, 0, 0 );

      }

    }

    geometry.setAttribute( 'position', new Float32BufferAttribute( vertices, 3 ) );
    geometry.setAttribute( 'color', new Float32BufferAttribute( colors, 3 ) );

    const material = new LineBasicMaterial( { vertexColors: true, depthTest: false, depthWrite: false, toneMapped: false, transparent: true } );

    super( geometry, material );

    ( this as { isSkeletonHelper: boolean } ).isSkeletonHelper = true;

    this.type = 'SkeletonHelper';

    this.root = object;
    this.bones = bones;

    this.matrix = object.matrixWorld;
    this.matrixAutoUpdate = false;

    // colors

    const color1 = new Color( 0x0000ff );
    const color2 = new Color( 0x00ff00 );

    this.setColors( color1, color2 );

    registerUpdateHook( this, 'after', updateSkeletonHelperPositions );

  }

  override updateMatrixWorld( force?: boolean ): void {

    updateSkeletonHelperPositions( this );

    super.updateMatrixWorld( force );

  }

  /** Defines the colors of the helper. */
  setColors( color1: Color, color2: Color ): SkeletonHelper {

    const geometry = this.geometry;
    const colorAttribute = geometry.getAttribute( 'color' ) as Float32BufferAttribute;

    for ( let i = 0; i < colorAttribute.count; i += 2 ) {

      colorAttribute.setXYZ( i, color1.r, color1.g, color1.b );
      colorAttribute.setXYZ( i + 1, color2.r, color2.g, color2.b );

    }

    colorAttribute.needsUpdate = true;

    return this;

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.geometry.dispose();
    ( this.material as LineBasicMaterial ).dispose();

  }

}

function getBoneList( object: Object3D ): Bone[] {

  const boneList: Bone[] = [];

  if ( ( object as Bone ).isBone === true ) {

    boneList.push( object as Bone );

  }

  for ( let i = 0; i < object.children.length; i ++ ) {

    boneList.push( ...getBoneList( object.children[ i ]! ) );

  }

  return boneList;

}
