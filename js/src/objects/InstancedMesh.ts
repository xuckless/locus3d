// A mesh drawn many times with per-instance matrices, colors and morph influences; behaviour-identical to three.js InstancedMesh.
// Translated from three.js r187 src/objects/InstancedMesh.js

import { InstancedBufferAttribute } from '../core/InstancedBufferAttribute.ts';
import type { BufferAttributeJSON } from '../core/BufferAttribute.ts';
import type { BufferGeometry } from '../core/BufferGeometry.ts';
import type { Object3DEventMap, Object3DJSON } from '../core/Object3D.ts';
import type { Intersection, Raycaster } from '../core/Raycaster.ts';
import type { Material } from '../materials/Material.ts';
import { Mesh } from './Mesh.ts';
import type { MeshJSONObject } from './ObjectsInterfaces.ts';
import { Box3 } from '../math/Box3.ts';
import type { Color } from '../math/Color.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Sphere } from '../math/Sphere.ts';
import { DataTexture } from '../textures/DataTexture.ts';
import { FloatType, RedFormat } from '../constants.ts';

const _instanceLocalMatrix = /*@__PURE__*/ new Matrix4();
const _instanceWorldMatrix = /*@__PURE__*/ new Matrix4();
const _instanceIntersects: Intersection[] = [];

const _box3 = /*@__PURE__*/ new Box3();
const _identity = /*@__PURE__*/ new Matrix4();
const _mesh = /*@__PURE__*/ new Mesh();
const _sphere = /*@__PURE__*/ new Sphere();

export interface InstancedMeshJSONObject extends MeshJSONObject {
  count: number;
  instanceMatrix: BufferAttributeJSON;
  instanceColor?: BufferAttributeJSON;
}

export interface InstancedMeshJSON extends Object3DJSON {
  object: InstancedMeshJSONObject;
}

export class InstancedMesh<
  TGeometry extends BufferGeometry = BufferGeometry,
  TMaterial extends Material | Material[] = Material | Material[],
  TEventMap extends Object3DEventMap = Object3DEventMap,
> extends Mesh<TGeometry, TMaterial, TEventMap> {

  declare readonly isInstancedMesh: true;
  declare instanceMatrix: InstancedBufferAttribute;
  declare instanceColor: InstancedBufferAttribute | null;
  declare morphTexture: DataTexture | null;
  declare count: number;
  declare boundingBox: Box3 | null;
  declare boundingSphere: Sphere | null;

  constructor( geometry: TGeometry | undefined, material: TMaterial | undefined, count: number ) {

    super( geometry, material );

    this.isInstancedMesh = true;

    this.instanceMatrix = new InstancedBufferAttribute( new Float32Array( count * 16 ), 16 );
    this.instanceColor = null;
    this.morphTexture = null;

    this.count = count;

    this.boundingBox = null;
    this.boundingSphere = null;

    for ( let i = 0; i < count; i ++ ) {

      this.setMatrixAt( i, _identity );

    }

  }

  computeBoundingBox(): void {

    const geometry = this.geometry;
    const count = this.count;

    if ( this.boundingBox === null ) {

      this.boundingBox = new Box3();

    }

    if ( geometry.boundingBox === null ) {

      geometry.computeBoundingBox();

    }

    this.boundingBox.makeEmpty();

    for ( let i = 0; i < count; i ++ ) {

      this.getMatrixAt( i, _instanceLocalMatrix );

      _box3.copy( geometry.boundingBox! ).applyMatrix4( _instanceLocalMatrix );

      this.boundingBox.union( _box3 );

    }

  }

  computeBoundingSphere(): void {

    const geometry = this.geometry;
    const count = this.count;

    if ( this.boundingSphere === null ) {

      this.boundingSphere = new Sphere();

    }

    if ( geometry.boundingSphere === null ) {

      geometry.computeBoundingSphere();

    }

    this.boundingSphere.makeEmpty();

    for ( let i = 0; i < count; i ++ ) {

      this.getMatrixAt( i, _instanceLocalMatrix );

      _sphere.copy( geometry.boundingSphere! ).applyMatrix4( _instanceLocalMatrix );

      this.boundingSphere.union( _sphere );

    }

  }

  override copy( source: InstancedMesh<TGeometry, TMaterial, TEventMap>, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.instanceMatrix.copy( source.instanceMatrix );

    this.morphTexture = source.morphTexture !== null ? source.morphTexture.clone() : null;
    this.instanceColor = source.instanceColor !== null ? source.instanceColor.clone() as InstancedBufferAttribute : null;

    this.count = source.count;

    this.boundingBox = source.boundingBox !== null ? source.boundingBox.clone() : null;
    this.boundingSphere = source.boundingSphere !== null ? source.boundingSphere.clone() : null;

    return this;

  }

  getColorAt( index: number, color: Color ): Color {

    if ( this.instanceColor === null ) {

      return color.setRGB( 1, 1, 1 );

    } else {

      return color.fromArray( this.instanceColor.array as unknown as number[], index * 3 );

    }

  }

  getMatrixAt( index: number, matrix: Matrix4 ): Matrix4 {

    return matrix.fromArray( this.instanceMatrix.array as unknown as number[], index * 16 );

  }

  getMorphAt( index: number, object: Mesh ): void {

    const objectInfluences = object.morphTargetInfluences!;

    const array = ( this.morphTexture!.source.data as { data: ArrayLike<number> } ).data;

    const len = objectInfluences.length + 1; // All influences + the baseInfluenceSum

    const dataIndex = index * len + 1; // Skip the baseInfluenceSum at the beginning

    for ( let i = 0; i < objectInfluences.length; i ++ ) {

      objectInfluences[ i ] = array[ dataIndex + i ]!;

    }

  }

  override raycast( raycaster: Raycaster, intersects: Intersection[] ): void {

    const matrixWorld = this.matrixWorld;
    const raycastTimes = this.count;

    _mesh.geometry = this.geometry;
    _mesh.material = this.material as never;

    if ( _mesh.material === undefined ) return;

    // test with bounding sphere first

    if ( this.boundingSphere === null ) this.computeBoundingSphere();

    _sphere.copy( this.boundingSphere! );
    _sphere.applyMatrix4( matrixWorld );

    if ( raycaster.ray.intersectsSphere( _sphere ) === false ) return;

    // now test each instance

    for ( let instanceId = 0; instanceId < raycastTimes; instanceId ++ ) {

      // calculate the world matrix for each instance

      this.getMatrixAt( instanceId, _instanceLocalMatrix );

      _instanceWorldMatrix.multiplyMatrices( matrixWorld, _instanceLocalMatrix );

      // the mesh represents this single instance

      _mesh.matrixWorld = _instanceWorldMatrix;

      _mesh.raycast( raycaster, _instanceIntersects );

      // process the result of raycast

      for ( let i = 0, l = _instanceIntersects.length; i < l; i ++ ) {

        const intersect = _instanceIntersects[ i ]!;
        intersect.instanceId = instanceId;
        intersect.object = this;
        intersects.push( intersect );

      }

      _instanceIntersects.length = 0;

    }

  }

  setColorAt( index: number, color: Color ): this {

    if ( this.instanceColor === null ) {

      this.instanceColor = new InstancedBufferAttribute( new Float32Array( this.instanceMatrix.count * 3 ).fill( 1 ), 3 );

    }

    color.toArray( this.instanceColor.array as unknown as number[], index * 3 );

    return this;

  }

  setMatrixAt( index: number, matrix: Matrix4 ): this {

    matrix.toArray( this.instanceMatrix.array as unknown as number[], index * 16 );

    return this;

  }

  setMorphAt( index: number, object: Mesh ): this {

    const objectInfluences = object.morphTargetInfluences!;

    const len = objectInfluences.length + 1; // morphBaseInfluence + all influences

    if ( this.morphTexture === null ) {

      this.morphTexture = new DataTexture( new Float32Array( len * this.count ), len, this.count, RedFormat, FloatType );

    }

    const array = ( this.morphTexture.source.data as { data: Float32Array } ).data;

    let morphInfluencesSum = 0;

    for ( let i = 0; i < objectInfluences.length; i ++ ) {

      morphInfluencesSum += objectInfluences[ i ]!;

    }

    const morphBaseInfluence = this.geometry.morphTargetsRelative ? 1 : 1 - morphInfluencesSum;

    const dataIndex = len * index;

    array[ dataIndex ] = morphBaseInfluence;

    array.set( objectInfluences, dataIndex + 1 );

    return this;

  }

  override updateMorphTargets(): void {

  }

  override dispose(): void {

    super.dispose();

    this.instanceMatrix.dispose();

    if ( this.instanceColor !== null ) {

      this.instanceColor.dispose();

    }

    if ( this.morphTexture !== null ) {

      this.morphTexture.dispose();
      this.morphTexture = null;

    }

  }

}
