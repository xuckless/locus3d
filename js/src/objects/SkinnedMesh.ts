// A mesh whose vertices are deformed by a Skeleton; behaviour-identical to three.js SkinnedMesh, including its raycast.
// Translated from three.js r187 src/objects/SkinnedMesh.js
// Locus-only: bindMatrixInverse is refreshed in updateMatrixWorld as in three, and for deferred renders (which never call it on
// main) by its 'after' update hook (core/update-hooks.ts), which the renderer runs for the root it deferred.

import type { BufferGeometry } from '../core/BufferGeometry.ts';
import type { Object3DEventMap } from '../core/Object3D.ts';
import type { Intersection, Raycaster } from '../core/Raycaster.ts';
import type { Material } from '../materials/Material.ts';
import { Mesh } from './Mesh.ts';
import type { MeshJSONObject } from './ObjectsInterfaces.ts';
import type { Skeleton } from './Skeleton.ts';
import { Box3 } from '../math/Box3.ts';
import type { Matrix4Tuple } from '../math/Matrix4.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Sphere } from '../math/Sphere.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Vector4 } from '../math/Vector4.ts';
import { Ray } from '../math/Ray.ts';
import { AttachedBindMode, DetachedBindMode } from '../constants.ts';
import type { BindMode } from '../constants.ts';
import { registerUpdateHook } from '../core/update-hooks.ts';
import { warn } from '../utils.ts';

/** The body three runs in SkinnedMesh.updateMatrixWorld after the base update. */
const updateBindMatrixInverse = ( mesh: SkinnedMesh ): void => {

  if ( mesh.bindMode === AttachedBindMode ) {

    mesh.bindMatrixInverse.copy( mesh.matrixWorld ).invert();

  } else if ( mesh.bindMode === DetachedBindMode ) {

    mesh.bindMatrixInverse.copy( mesh.bindMatrix ).invert();

  } else {

    warn( 'SkinnedMesh: Unrecognized bindMode: ' + mesh.bindMode );

  }

};

const _baseVector = /*@__PURE__*/ new Vector4();
const _skinIndex = /*@__PURE__*/ new Vector4();
const _skinWeight = /*@__PURE__*/ new Vector4();

const _vector4 = /*@__PURE__*/ new Vector4();
const _matrix4 = /*@__PURE__*/ new Matrix4();
const _vertex = /*@__PURE__*/ new Vector3();

const _sphere = /*@__PURE__*/ new Sphere();
const _inverseMatrix = /*@__PURE__*/ new Matrix4();
const _ray = /*@__PURE__*/ new Ray();

export interface SkinnedMeshJSONObject extends MeshJSONObject {
  bindMode: BindMode;
  bindMatrix: Matrix4Tuple;
  skeleton?: string;
}

export class SkinnedMesh<
  TGeometry extends BufferGeometry = BufferGeometry,
  TMaterial extends Material | Material[] = Material | Material[],
  TEventMap extends Object3DEventMap = Object3DEventMap,
> extends Mesh<TGeometry, TMaterial, TEventMap> {

  declare readonly isSkinnedMesh: true;
  declare bindMode: BindMode;
  declare bindMatrix: Matrix4;
  declare bindMatrixInverse: Matrix4;
  /** Null until computed (typed non-null like @types/three). */
  declare boundingBox: Box3;
  /** Null until computed (typed non-null like @types/three). */
  declare boundingSphere: Sphere;
  declare skeleton: Skeleton;

  constructor( geometry?: TGeometry, material?: TMaterial ) {

    super( geometry, material );

    this.isSkinnedMesh = true;

    this.type = 'SkinnedMesh';

    this.bindMode = AttachedBindMode;
    this.bindMatrix = new Matrix4();
    this.bindMatrixInverse = new Matrix4();

    this.boundingBox = null as unknown as Box3;
    this.boundingSphere = null as unknown as Sphere;

    registerUpdateHook( this, 'after', updateBindMatrixInverse ); // deferred renders (core/update-hooks.ts)

  }

  computeBoundingBox(): void {

    const geometry = this.geometry;

    if ( this.boundingBox === null ) {

      this.boundingBox = new Box3();

    }

    this.boundingBox.makeEmpty();

    const positionAttribute = geometry.getAttribute( 'position' );

    for ( let i = 0; i < positionAttribute.count; i ++ ) {

      this.getVertexPosition( i, _vertex );
      this.boundingBox.expandByPoint( _vertex );

    }

  }

  computeBoundingSphere(): void {

    const geometry = this.geometry;

    if ( this.boundingSphere === null ) {

      this.boundingSphere = new Sphere();

    }

    this.boundingSphere.makeEmpty();

    const positionAttribute = geometry.getAttribute( 'position' );

    for ( let i = 0; i < positionAttribute.count; i ++ ) {

      this.getVertexPosition( i, _vertex );
      this.boundingSphere.expandByPoint( _vertex );

    }

  }

  override copy( source: SkinnedMesh<TGeometry, TMaterial, TEventMap>, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.bindMode = source.bindMode;
    this.bindMatrix.copy( source.bindMatrix );
    this.bindMatrixInverse.copy( source.bindMatrixInverse );

    this.skeleton = source.skeleton;

    this.boundingBox = source.boundingBox !== null ? source.boundingBox.clone() : null as unknown as Box3;
    this.boundingSphere = source.boundingSphere !== null ? source.boundingSphere.clone() : null as unknown as Sphere;

    return this;

  }

  override raycast( raycaster: Raycaster, intersects: Intersection[] ): void {

    const material = this.material;
    const matrixWorld = this.matrixWorld;

    if ( material === undefined ) return;

    // test with bounding sphere in world space

    if ( this.boundingSphere === null ) this.computeBoundingSphere();

    _sphere.copy( this.boundingSphere );
    _sphere.applyMatrix4( matrixWorld );

    if ( raycaster.ray.intersectsSphere( _sphere ) === false ) return;

    // convert ray to local space of skinned mesh

    _inverseMatrix.copy( matrixWorld ).invert();
    _ray.copy( raycaster.ray ).applyMatrix4( _inverseMatrix );

    // test with bounding box in local space

    if ( this.boundingBox !== null ) {

      if ( _ray.intersectsBox( this.boundingBox ) === false ) return;

    }

    // test for intersections with geometry

    this._computeIntersections( raycaster, intersects, _ray );

  }

  override getVertexPosition( index: number, target: Vector3 ): Vector3 {

    super.getVertexPosition( index, target );

    this.applyBoneTransform( index, target );

    return target;

  }

  bind( skeleton: Skeleton, bindMatrix?: Matrix4 ): void {

    this.skeleton = skeleton;

    if ( bindMatrix === undefined ) {

      this.updateMatrixWorld( true );

      this.skeleton.calculateInverses();

      bindMatrix = this.matrixWorld;

    }

    this.bindMatrix.copy( bindMatrix );
    this.bindMatrixInverse.copy( bindMatrix ).invert();

  }

  pose(): void {

    this.skeleton.pose();

  }

  normalizeSkinWeights(): void {

    const vector = new Vector4();

    const skinWeight = this.geometry.attributes.skinWeight!;

    for ( let i = 0, l = skinWeight.count; i < l; i ++ ) {

      vector.fromBufferAttribute( skinWeight, i );

      const scale = 1.0 / vector.manhattanLength();

      if ( scale !== Infinity ) {

        vector.multiplyScalar( scale );

      } else {

        vector.set( 1, 0, 0, 0 ); // do something reasonable

      }

      skinWeight.setXYZW( i, vector.x, vector.y, vector.z, vector.w );

    }

  }

  override updateMatrixWorld( force?: boolean ): void {

    super.updateMatrixWorld( force );

    updateBindMatrixInverse( this );

  }

  applyBoneTransform( index: number, vector: Vector3 ): Vector3;
  applyBoneTransform( index: number, vector: Vector4 ): Vector4;
  applyBoneTransform( index: number, vector: Vector3 | Vector4 ): Vector3 | Vector4;
  applyBoneTransform( index: number, target: Vector3 | Vector4 ): Vector3 | Vector4 {

    const skeleton = this.skeleton;
    const geometry = this.geometry;

    _skinIndex.fromBufferAttribute( geometry.attributes.skinIndex!, index );
    _skinWeight.fromBufferAttribute( geometry.attributes.skinWeight!, index );

    if ( ( target as Vector4 ).isVector4 ) {

      _baseVector.copy( target as Vector4 );
      ( target as Vector4 ).set( 0, 0, 0, 0 );

    } else {

      _baseVector.set( target.x, target.y, target.z, 1 );
      ( target as Vector3 ).set( 0, 0, 0 );

    }

    _baseVector.applyMatrix4( this.bindMatrix );

    for ( let i = 0; i < 4; i ++ ) {

      const weight = _skinWeight.getComponent( i );

      if ( weight !== 0 ) {

        const boneIndex = _skinIndex.getComponent( i );

        _matrix4.multiplyMatrices( skeleton.bones[ boneIndex ]!.matrixWorld, skeleton.boneInverses[ boneIndex ]! );

        ( target as Vector3 ).addScaledVector( _vector4.copy( _baseVector ).applyMatrix4( _matrix4 ) as never, weight );

      }

    }

    if ( ( target as Vector4 ).isVector4 ) {

      // ensure the homogenous coordinate remains unchanged after vector operations
      ( target as Vector4 ).w = _baseVector.w;

    }

    return ( target as Vector3 ).applyMatrix4( this.bindMatrixInverse );

  }

}
