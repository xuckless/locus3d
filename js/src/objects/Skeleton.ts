// A set of bones with their inverse bind matrices, flattened for skinning; behaviour-identical to three.js Skeleton.
// Translated from three.js r187 src/objects/Skeleton.js

import { RGBAFormat, FloatType } from '../constants.ts';
import { Bone } from './Bone.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import type { Matrix4Tuple } from '../math/Matrix4.ts';
import { DataTexture } from '../textures/DataTexture.ts';
import { generateUUID } from '../math/MathUtils.ts';
import { warn } from '../utils.ts';

const _offsetMatrix = /*@__PURE__*/ new Matrix4();
const _identityMatrix = /*@__PURE__*/ new Matrix4();

export interface SkeletonJSON {
  metadata: { version: number; type: string; generator: string };
  bones: string[];
  boneInverses: Matrix4Tuple[];
  uuid: string;
}

export class Skeleton {

  declare uuid: string;
  declare bones: Bone[];
  declare boneInverses: Matrix4[];
  declare boneMatrices: Float32Array | null;
  declare previousBoneMatrices: Float32Array | null;
  declare boneTexture: DataTexture | null;
  declare previousBoneTexture: DataTexture | null;
  /** Declared by @types/three; three r187 never sets it. */
  declare frame: number;

  constructor( bones: Bone[] = [], boneInverses: Matrix4[] = [] ) {

    this.uuid = generateUUID();

    this.bones = bones.slice( 0 );
    this.boneInverses = boneInverses;
    this.boneMatrices = null;
    this.previousBoneMatrices = null;

    this.boneTexture = null;
    this.previousBoneTexture = null;

    this.init();

  }

  init(): void {

    const bones = this.bones;
    const boneInverses = this.boneInverses;

    this.boneMatrices = new Float32Array( bones.length * 16 );

    // calculate inverse bone matrices if necessary

    if ( boneInverses.length === 0 ) {

      this.calculateInverses();

    } else {

      // handle special case

      if ( bones.length !== boneInverses.length ) {

        warn( 'Skeleton: Number of inverse bone matrices does not match amount of bones.' );

        this.boneInverses = [];

        for ( let i = 0, il = this.bones.length; i < il; i ++ ) {

          this.boneInverses.push( new Matrix4() );

        }

      }

    }

  }

  calculateInverses(): void {

    this.boneInverses.length = 0;

    for ( let i = 0, il = this.bones.length; i < il; i ++ ) {

      const inverse = new Matrix4();

      if ( this.bones[ i ] ) {

        inverse.copy( this.bones[ i ]!.matrixWorld ).invert();

      }

      this.boneInverses.push( inverse );

    }

  }

  pose(): void {

    // recover the bind-time world matrices

    for ( let i = 0, il = this.bones.length; i < il; i ++ ) {

      const bone = this.bones[ i ];

      if ( bone ) {

        bone.matrixWorld.copy( this.boneInverses[ i ]! ).invert();

      }

    }

    // compute the local matrices, positions, rotations and scales

    for ( let i = 0, il = this.bones.length; i < il; i ++ ) {

      const bone = this.bones[ i ];

      if ( bone ) {

        if ( bone.parent && ( bone.parent as { isBone?: boolean } ).isBone ) {

          bone.matrix.copy( bone.parent.matrixWorld ).invert();
          bone.matrix.multiply( bone.matrixWorld );

        } else {

          bone.matrix.copy( bone.matrixWorld );

        }

        bone.matrix.decompose( bone.position, bone.quaternion, bone.scale );

      }

    }

  }

  update(): void {

    const bones = this.bones;
    const boneInverses = this.boneInverses;
    const boneMatrices = this.boneMatrices!;
    const boneTexture = this.boneTexture;

    // flatten bone matrices to array

    for ( let i = 0, il = bones.length; i < il; i ++ ) {

      // compute the offset between the current and the original transform

      const matrix = bones[ i ] ? bones[ i ]!.matrixWorld : _identityMatrix;

      _offsetMatrix.multiplyMatrices( matrix, boneInverses[ i ]! );
      _offsetMatrix.toArray( boneMatrices, i * 16 );

    }

    if ( boneTexture !== null ) {

      boneTexture.needsUpdate = true;

    }

  }

  clone(): Skeleton {

    return new Skeleton( this.bones, this.boneInverses );

  }

  computeBoneTexture(): this {

    // layout (1 matrix = 4 pixels)
    //      RGBA RGBA RGBA RGBA (=> column1, column2, column3, column4)
    //  with  8x8  pixel texture max   16 bones * 4 pixels =  (8 * 8)
    //       16x16 pixel texture max   64 bones * 4 pixels = (16 * 16)
    //       32x32 pixel texture max  256 bones * 4 pixels = (32 * 32)
    //       64x64 pixel texture max 1024 bones * 4 pixels = (64 * 64)

    let size = Math.sqrt( this.bones.length * 4 ); // 4 pixels needed for 1 matrix
    size = Math.ceil( size / 4 ) * 4;
    size = Math.max( size, 4 );

    const boneMatrices = new Float32Array( size * size * 4 ); // 4 floats per RGBA pixel
    boneMatrices.set( this.boneMatrices! ); // copy current values

    const boneTexture = new DataTexture( boneMatrices, size, size, RGBAFormat, FloatType );
    boneTexture.needsUpdate = true;

    this.boneMatrices = boneMatrices;
    this.boneTexture = boneTexture;

    return this;

  }

  getBoneByName( name: string ): undefined | Bone {

    for ( let i = 0, il = this.bones.length; i < il; i ++ ) {

      const bone = this.bones[ i ]!;

      if ( bone.name === name ) {

        return bone;

      }

    }

    return undefined;

  }

  dispose(): void {

    if ( this.boneTexture !== null ) {

      this.boneTexture.dispose();

      this.boneTexture = null;

    }

    if ( this.previousBoneTexture !== null ) {

      this.previousBoneTexture.dispose();

      this.previousBoneTexture = null;

    }

  }

  fromJSON( json: SkeletonJSON, bones: Record<string, Bone> ): void;
  fromJSON( json: SkeletonJSON, bones: Record<string, Bone> ): this {

    this.uuid = json.uuid;

    for ( let i = 0, l = json.bones.length; i < l; i ++ ) {

      const uuid = json.bones[ i ]!;
      let bone = bones[ uuid ];

      if ( bone === undefined ) {

        warn( 'Skeleton: No bone found with UUID:', uuid );
        bone = new Bone();

      }

      this.bones.push( bone );
      this.boneInverses.push( new Matrix4().fromArray( json.boneInverses[ i ]! ) );

    }

    this.init();

    return this;

  }

  toJSON(): SkeletonJSON {

    const data: SkeletonJSON = {
      metadata: {
        version: 4.7,
        type: 'Skeleton',
        generator: 'Skeleton.toJSON'
      },
      bones: [],
      boneInverses: [],
      uuid: undefined as unknown as string
    };

    data.uuid = this.uuid;

    const bones = this.bones;
    const boneInverses = this.boneInverses;

    for ( let i = 0, l = bones.length; i < l; i ++ ) {

      const bone = bones[ i ]!;
      data.bones.push( bone.uuid );

      const boneInverse = boneInverses[ i ]!;
      data.boneInverses.push( boneInverse.toArray() );

    }

    return data;

  }

}
