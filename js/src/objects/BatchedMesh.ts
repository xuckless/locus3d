// A mesh drawing many geometries as instances out of one shared buffer; behaviour-identical to three.js BatchedMesh, including
// its raycast and the multi-draw bookkeeping of onBeforeRender/onBeforeShadow (renderer arguments are structural, see ObjectsInterfaces.ts).
// Translated from three.js r187 src/objects/BatchedMesh.js

import { BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import type { Intersection, Raycaster } from '../core/Raycaster.ts';
import type { Camera } from '../cameras/Camera.ts';
import type { Material } from '../materials/Material.ts';
import { DataTexture } from '../textures/DataTexture.ts';
import { FloatType, RedIntegerFormat, UnsignedIntType, RGBAFormat } from '../constants.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Mesh } from './Mesh.ts';
import { ColorManagement } from '../math/ColorManagement.ts';
import { Box3 } from '../math/Box3.ts';
import { Sphere } from '../math/Sphere.ts';
import { Frustum } from '../math/Frustum.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Vector4 } from '../math/Vector4.ts';
import { Color } from '../math/Color.ts';
import { FrustumArray } from '../math/FrustumArray.ts';
import type { BatchedDrawMaterialLike, BatchedGeometryInfo, BatchedInstanceInfo, BatchedRenderItem, BatchedRendererLike } from './ObjectsInterfaces.ts';

export type { BatchedGeometryInfo, BatchedInstanceInfo, BatchedRenderItem } from './ObjectsInterfaces.ts';

export interface BatchedMeshGeometryRange {
  vertexStart: number;
  vertexCount: number;
  reservedVertexCount: number;
  indexStart: number;
  indexCount: number;
  reservedIndexCount: number;
  start: number;
  count: number;
}

function ascIdSort( a: number, b: number ): number {

  return a - b;

}

function sortOpaque( a: BatchedRenderItem, b: BatchedRenderItem ): number {

  return a.z - b.z;

}

function sortTransparent( a: BatchedRenderItem, b: BatchedRenderItem ): number {

  return b.z - a.z;

}

class MultiDrawRenderList {

  declare index: number;
  declare pool: BatchedRenderItem[];
  declare list: BatchedRenderItem[];

  constructor() {

    this.index = 0;
    this.pool = [];
    this.list = [];

  }

  push( start: number, count: number, z: number, index: number ): void {

    const pool = this.pool;
    const list = this.list;
    if ( this.index >= pool.length ) {

      pool.push( {

        start: - 1,
        count: - 1,
        z: - 1,
        index: - 1,

      } );

    }

    const item = pool[ this.index ]!;
    list.push( item );
    this.index ++;

    item.start = start;
    item.count = count;
    item.z = z;
    item.index = index;

  }

  reset(): void {

    this.list.length = 0;
    this.index = 0;

  }

}

const _matrix = /*@__PURE__*/ new Matrix4();
const _whiteColor = /*@__PURE__*/ new Color( 1, 1, 1 );
const _frustum = /*@__PURE__*/ new Frustum();
const _frustumArray = /*@__PURE__*/ new FrustumArray();
const _box = /*@__PURE__*/ new Box3();
const _sphere = /*@__PURE__*/ new Sphere();
const _vector = /*@__PURE__*/ new Vector3();
const _cameraPosition = /*@__PURE__*/ new Vector3();
const _forward = /*@__PURE__*/ new Vector3();
const _temp = /*@__PURE__*/ new Vector3();
const _renderList = /*@__PURE__*/ new MultiDrawRenderList();
const _mesh = /*@__PURE__*/ new Mesh();
const _batchIntersects: Intersection[] = [];

type AttributeLike = {
  itemSize: number;
  count: number;
  array: ArrayLike<number> & { constructor: Function; set( source: ArrayLike<number>, offset?: number ): void; copyWithin( target: number, start: number, end?: number ): unknown };
  isInterleavedBufferAttribute?: boolean;
  needsUpdate: boolean;
  setComponent( index: number, component: number, value: number ): unknown;
  getComponent( index: number, component: number ): number;
  addUpdateRange( start: number, count: number ): void;
};

// @TODO: SkinnedMesh support?
// @TODO: geometry.groups support?
// @TODO: geometry.drawRange support?
// @TODO: geometry.morphAttributes support?
// @TODO: Support uniform parameter per geometry
// @TODO: Add an "instance blend" attribute

// copies data from attribute "src" into "target" starting at "targetOffset"
function copyAttributeData( src: AttributeLike, target: AttributeLike, targetOffset = 0 ): void {

  const itemSize = target.itemSize;
  if ( src.isInterleavedBufferAttribute || src.array.constructor !== target.array.constructor ) {

    // use the component getters and setters if the array data cannot be copied directly
    const vertexCount = src.count;
    for ( let i = 0; i < vertexCount; i ++ ) {

      for ( let c = 0; c < itemSize; c ++ ) {

        target.setComponent( i + targetOffset, c, src.getComponent( i, c ) );

      }

    }

  } else {

    // faster copy approach using typed array set function
    target.array.set( src.array, targetOffset * itemSize );

  }

  target.needsUpdate = true;

}

// safely copies array contents to a potentially smaller array
type ArrayContents = ArrayLike<number> & { constructor: Function; buffer: ArrayBufferLike; set( source: ArrayLike<number> ): void; [ index: number ]: number };

function copyArrayContents( src: ArrayContents, target: ArrayContents ): void {

  if ( src.constructor !== target.constructor ) {

    // if arrays are of a different type (eg due to index size increasing) then data must be per-element copied
    const len = Math.min( src.length, target.length );
    for ( let i = 0; i < len; i ++ ) {

      target[ i ] = src[ i ]!;

    }

  } else {

    // if the arrays use the same data layout we can use a fast block copy
    const len = Math.min( src.length, target.length );
    target.set( new ( src.constructor as new ( buffer: ArrayBufferLike, offset: number, length: number ) => ArrayLike<number> )( src.buffer, 0, len ) );

  }

}

type CustomSort = ( this: BatchedMesh, list: Array<{ start: number; count: number; z: number }>, camera: Camera ) => void;

/**
 * A special version of a mesh with multi draw batch rendering support. Use this class if you have to render a large number of objects with the same
 * material but with different geometries or world transformations.
 */
export class BatchedMesh extends Mesh<BufferGeometry, Material> {

  declare readonly isBatchedMesh: true;
  declare perObjectFrustumCulled: boolean;
  declare sortObjects: boolean;
  declare boundingBox: Box3 | null;
  declare boundingSphere: Sphere | null;
  declare customSort: CustomSort | null;
  declare _instanceInfo: BatchedInstanceInfo[];
  declare _geometryInfo: BatchedGeometryInfo[];
  declare _availableInstanceIds: number[];
  declare _availableGeometryIds: number[];
  declare _nextIndexStart: number;
  declare _nextVertexStart: number;
  declare _geometryCount: number;
  declare _visibilityChanged: boolean;
  declare _geometryInitialized: boolean;
  declare _maxInstanceCount: number;
  declare _maxVertexCount: number;
  declare _maxIndexCount: number;
  declare _multiDrawCounts: Int32Array;
  declare _multiDrawStarts: Int32Array;
  declare _multiDrawCount: number;
  declare _multiDrawBytesPerElement: number;
  declare _mergedDrawCounts: Int32Array;
  declare _mergedDrawStarts: Int32Array;
  declare _mergedDrawInstanceCounts: Int32Array;
  declare _mergedDrawCount: number;
  declare _matricesTexture: DataTexture;
  declare _indirectTexture: DataTexture;
  declare _colorsTexture: DataTexture | null;
  declare _previousMatricesTexture: DataTexture | null;

  get maxInstanceCount(): number {

    return this._maxInstanceCount;

  }

  get instanceCount(): number {

    return this._instanceInfo.length - this._availableInstanceIds.length;

  }

  get unusedVertexCount(): number {

    return this._maxVertexCount - this._nextVertexStart;

  }

  get unusedIndexCount(): number {

    return this._maxIndexCount - this._nextIndexStart;

  }

  constructor( maxInstanceCount: number, maxVertexCount: number, maxIndexCount: number = maxVertexCount * 2, material?: Material ) {

    super( new BufferGeometry(), material );

    this.isBatchedMesh = true;
    this.perObjectFrustumCulled = true;
    this.sortObjects = true;
    this.boundingBox = null;
    this.boundingSphere = null;
    this.customSort = null;

    this._instanceInfo = [];
    this._geometryInfo = [];
    this._availableInstanceIds = [];
    this._availableGeometryIds = [];

    this._nextIndexStart = 0;
    this._nextVertexStart = 0;
    this._geometryCount = 0;

    this._visibilityChanged = true;
    this._geometryInitialized = false;

    this._maxInstanceCount = maxInstanceCount;
    this._maxVertexCount = maxVertexCount;
    this._maxIndexCount = maxIndexCount;

    this._multiDrawCounts = new Int32Array( maxInstanceCount );
    this._multiDrawStarts = new Int32Array( maxInstanceCount );
    this._multiDrawCount = 0;
    this._multiDrawBytesPerElement = 1;

    this._mergedDrawCounts = new Int32Array( maxInstanceCount );
    this._mergedDrawStarts = new Int32Array( maxInstanceCount );
    this._mergedDrawInstanceCounts = new Int32Array( maxInstanceCount );
    this._mergedDrawCount = 0;

    this._matricesTexture = null as unknown as DataTexture;
    this._indirectTexture = null as unknown as DataTexture;
    this._colorsTexture = null;
    this._previousMatricesTexture = null;

    this._initMatricesTexture();
    this._initIndirectTexture();

  }

  _initMatricesTexture(): void {

    // layout (1 matrix = 4 pixels)
    //      RGBA RGBA RGBA RGBA (=> column1, column2, column3, column4)
    //  with  8x8  pixel texture max   16 matrices * 4 pixels =  (8 * 8)
    //       16x16 pixel texture max   64 matrices * 4 pixels = (16 * 16)
    //       32x32 pixel texture max  256 matrices * 4 pixels = (32 * 32)
    //       64x64 pixel texture max 1024 matrices * 4 pixels = (64 * 64)

    let size = Math.sqrt( this._maxInstanceCount * 4 ); // 4 pixels needed for 1 matrix
    size = Math.ceil( size / 4 ) * 4;
    size = Math.max( size, 4 );

    const matricesArray = new Float32Array( size * size * 4 ); // 4 floats per RGBA pixel
    const matricesTexture = new DataTexture( matricesArray, size, size, RGBAFormat, FloatType );

    this._matricesTexture = matricesTexture;

  }

  _initIndirectTexture(): void {

    let size = Math.sqrt( this._maxInstanceCount );
    size = Math.ceil( size );

    const indirectArray = new Uint32Array( size * size );
    const indirectTexture = new DataTexture( indirectArray, size, size, RedIntegerFormat, UnsignedIntType );

    this._indirectTexture = indirectTexture;

  }

  _initColorsTexture(): void {

    let size = Math.sqrt( this._maxInstanceCount );
    size = Math.ceil( size );

    // 4 floats per RGBA pixel initialized to white
    const colorsArray = new Float32Array( size * size * 4 ).fill( 1 );
    const colorsTexture = new DataTexture( colorsArray, size, size, RGBAFormat, FloatType );
    colorsTexture.colorSpace = ColorManagement.workingColorSpace;

    this._colorsTexture = colorsTexture;

  }

  _initializeGeometry( reference: BufferGeometry ): void {

    const geometry = this.geometry;
    const maxVertexCount = this._maxVertexCount;
    const maxIndexCount = this._maxIndexCount;
    if ( this._geometryInitialized === false ) {

      for ( const attributeName in reference.attributes ) {

        const srcAttribute = reference.getAttribute( attributeName ) as unknown as BufferAttribute;
        const { array, itemSize, normalized } = srcAttribute;

        const dstArray = new ( array.constructor as new ( length: number ) => ArrayLike<number> )( maxVertexCount * itemSize );
        const dstAttribute = new BufferAttribute( dstArray as never, itemSize, normalized );

        geometry.setAttribute( attributeName, dstAttribute );

      }

      if ( reference.getIndex() !== null ) {

        // Reserve last u16 index for primitive restart.
        const indexArray = maxVertexCount > 65535
          ? new Uint32Array( maxIndexCount )
          : new Uint16Array( maxIndexCount );

        geometry.setIndex( new BufferAttribute( indexArray, 1 ) );

      }

      this._geometryInitialized = true;

    }

  }

  // Make sure the geometry is compatible with the existing combined geometry attributes
  _validateGeometry( geometry: BufferGeometry ): void {

    // check that the geometry doesn't have a version of our reserved index attribute
    const batchGeometry = this.geometry;
    if ( Boolean( geometry.getIndex() ) !== Boolean( batchGeometry.getIndex() ) ) {

      throw new Error( 'THREE.BatchedMesh: All geometries must consistently have "index".' );

    }

    for ( const attributeName in batchGeometry.attributes ) {

      if ( ! geometry.hasAttribute( attributeName ) ) {

        throw new Error( `THREE.BatchedMesh: Added geometry missing "${ attributeName }". All geometries must have consistent attributes.` );

      }

      const srcAttribute = geometry.getAttribute( attributeName ) as unknown as BufferAttribute;
      const dstAttribute = batchGeometry.getAttribute( attributeName ) as unknown as BufferAttribute;
      if ( srcAttribute.itemSize !== dstAttribute.itemSize || srcAttribute.normalized !== dstAttribute.normalized ) {

        throw new Error( `THREE.BatchedMesh: Added geometry attribute "${ attributeName }" has an inconsistent itemSize or normalized value.` );

      }

    }

  }

  validateInstanceId( instanceId: number ): void {

    const instanceInfo = this._instanceInfo;
    if ( instanceId < 0 || instanceId >= instanceInfo.length || instanceInfo[ instanceId ]!.active === false ) {

      throw new Error( `THREE.BatchedMesh: Invalid instanceId ${instanceId}. Instance is either out of range or has been deleted.` );

    }

  }

  validateGeometryId( geometryId: number ): void {

    const geometryInfoList = this._geometryInfo;
    if ( geometryId < 0 || geometryId >= geometryInfoList.length || geometryInfoList[ geometryId ]!.active === false ) {

      throw new Error( `THREE.BatchedMesh: Invalid geometryId ${geometryId}. Geometry is either out of range or has been deleted.` );

    }

  }

  setCustomSort( func: CustomSort | null ): this {

    this.customSort = func;
    return this;

  }

  computeBoundingBox(): void {

    if ( this.boundingBox === null ) {

      this.boundingBox = new Box3();

    }

    const boundingBox = this.boundingBox;
    const instanceInfo = this._instanceInfo;

    boundingBox.makeEmpty();
    for ( let i = 0, l = instanceInfo.length; i < l; i ++ ) {

      if ( instanceInfo[ i ]!.active === false ) continue;

      const geometryId = instanceInfo[ i ]!.geometryIndex;
      this.getMatrixAt( i, _matrix );
      this.getBoundingBoxAt( geometryId, _box )!.applyMatrix4( _matrix );
      boundingBox.union( _box );

    }

  }

  computeBoundingSphere(): void {

    if ( this.boundingSphere === null ) {

      this.boundingSphere = new Sphere();

    }

    const boundingSphere = this.boundingSphere;
    const instanceInfo = this._instanceInfo;

    boundingSphere.makeEmpty();
    for ( let i = 0, l = instanceInfo.length; i < l; i ++ ) {

      if ( instanceInfo[ i ]!.active === false ) continue;

      const geometryId = instanceInfo[ i ]!.geometryIndex;
      this.getMatrixAt( i, _matrix );
      this.getBoundingSphereAt( geometryId, _sphere )!.applyMatrix4( _matrix );
      boundingSphere.union( _sphere );

    }

  }

  addInstance( geometryId: number ): number {

    const atCapacity = this._instanceInfo.length >= this.maxInstanceCount;

    // ensure we're not over geometry
    if ( atCapacity && this._availableInstanceIds.length === 0 ) {

      throw new Error( 'THREE.BatchedMesh: Maximum item count reached.' );

    }

    const instanceInfo: BatchedInstanceInfo = {
      visible: true,
      active: true,
      geometryIndex: geometryId,
    };

    let drawId = null;

    // Prioritize using previously freed instance ids
    if ( this._availableInstanceIds.length > 0 ) {

      this._availableInstanceIds.sort( ascIdSort );

      drawId = this._availableInstanceIds.shift()!;
      this._instanceInfo[ drawId ] = instanceInfo;

    } else {

      drawId = this._instanceInfo.length;
      this._instanceInfo.push( instanceInfo );

    }

    const matricesTexture = this._matricesTexture;
    _matrix.identity().toArray( matricesTexture.image.data as unknown as number[], drawId * 16 );
    matricesTexture.needsUpdate = true;

    const colorsTexture = this._colorsTexture;
    if ( colorsTexture ) {

      _whiteColor.toArray( colorsTexture.image.data as unknown as number[], drawId * 4 );
      colorsTexture.needsUpdate = true;

    }

    this._visibilityChanged = true;
    return drawId;

  }

  addGeometry( geometry: BufferGeometry, reservedVertexCount = - 1, reservedIndexCount = - 1 ): number {

    this._initializeGeometry( geometry );

    this._validateGeometry( geometry );

    const geometryInfo: BatchedGeometryInfo = {
      // geometry information
      vertexStart: - 1,
      vertexCount: - 1,
      reservedVertexCount: - 1,

      indexStart: - 1,
      indexCount: - 1,
      reservedIndexCount: - 1,

      // draw range information
      start: - 1,
      count: - 1,

      // state
      boundingBox: null,
      boundingSphere: null,
      active: true,
    };

    const geometryInfoList = this._geometryInfo;
    geometryInfo.vertexStart = this._nextVertexStart;
    geometryInfo.reservedVertexCount = reservedVertexCount === - 1 ? geometry.getAttribute( 'position' ).count : reservedVertexCount;

    const index = geometry.getIndex();
    const hasIndex = index !== null;
    if ( hasIndex ) {

      geometryInfo.indexStart = this._nextIndexStart;
      geometryInfo.reservedIndexCount = reservedIndexCount === - 1 ? index.count : reservedIndexCount;

    }

    if (
      geometryInfo.indexStart !== - 1 &&
      geometryInfo.indexStart + geometryInfo.reservedIndexCount > this._maxIndexCount ||
      geometryInfo.vertexStart + geometryInfo.reservedVertexCount > this._maxVertexCount
    ) {

      throw new Error( 'THREE.BatchedMesh: Reserved space request exceeds the maximum buffer size.' );

    }

    // update id
    let geometryId;
    if ( this._availableGeometryIds.length > 0 ) {

      this._availableGeometryIds.sort( ascIdSort );

      geometryId = this._availableGeometryIds.shift()!;
      geometryInfoList[ geometryId ] = geometryInfo;

    } else {

      geometryId = this._geometryCount;
      this._geometryCount ++;
      geometryInfoList.push( geometryInfo );

    }

    // update the geometry
    this.setGeometryAt( geometryId, geometry );

    // increment the next geometry position
    this._nextIndexStart = geometryInfo.indexStart + geometryInfo.reservedIndexCount;
    this._nextVertexStart = geometryInfo.vertexStart + geometryInfo.reservedVertexCount;

    return geometryId;

  }

  setGeometryAt( geometryId: number, geometry: BufferGeometry ): number {

    if ( geometryId >= this._geometryCount ) {

      throw new Error( 'THREE.BatchedMesh: Maximum geometry count reached.' );

    }

    this._validateGeometry( geometry );

    const batchGeometry = this.geometry;
    const hasIndex = batchGeometry.getIndex() !== null;
    const dstIndex = batchGeometry.getIndex()!;
    const srcIndex = geometry.getIndex()!;
    const geometryInfo = this._geometryInfo[ geometryId ]!;
    if (
      hasIndex &&
      srcIndex.count > geometryInfo.reservedIndexCount ||
      geometry.attributes.position!.count > geometryInfo.reservedVertexCount
    ) {

      throw new Error( 'THREE.BatchedMesh: Reserved space not large enough for provided geometry.' );

    }

    // copy geometry buffer data over
    const vertexStart = geometryInfo.vertexStart;
    const reservedVertexCount = geometryInfo.reservedVertexCount;
    geometryInfo.vertexCount = geometry.getAttribute( 'position' ).count;

    for ( const attributeName in batchGeometry.attributes ) {

      // copy attribute data
      const srcAttribute = geometry.getAttribute( attributeName ) as unknown as AttributeLike;
      const dstAttribute = batchGeometry.getAttribute( attributeName ) as unknown as AttributeLike;
      copyAttributeData( srcAttribute, dstAttribute, vertexStart );

      // fill the rest in with zeroes
      const itemSize = srcAttribute.itemSize;
      for ( let i = srcAttribute.count, l = reservedVertexCount; i < l; i ++ ) {

        const index = vertexStart + i;
        for ( let c = 0; c < itemSize; c ++ ) {

          dstAttribute.setComponent( index, c, 0 );

        }

      }

      dstAttribute.needsUpdate = true;
      dstAttribute.addUpdateRange( vertexStart * itemSize, reservedVertexCount * itemSize );

    }

    // copy index
    if ( hasIndex ) {

      const indexStart = geometryInfo.indexStart;
      const reservedIndexCount = geometryInfo.reservedIndexCount;
      geometryInfo.indexCount = geometry.getIndex()!.count;

      // copy index data over
      for ( let i = 0; i < srcIndex.count; i ++ ) {

        dstIndex.setX( indexStart + i, vertexStart + srcIndex.getX( i ) );

      }

      // fill the rest in with zeroes
      for ( let i = srcIndex.count, l = reservedIndexCount; i < l; i ++ ) {

        dstIndex.setX( indexStart + i, vertexStart );

      }

      dstIndex.needsUpdate = true;
      dstIndex.addUpdateRange( indexStart, geometryInfo.reservedIndexCount );

    }

    // update the draw range
    geometryInfo.start = hasIndex ? geometryInfo.indexStart : geometryInfo.vertexStart;
    geometryInfo.count = hasIndex ? geometryInfo.indexCount : geometryInfo.vertexCount;

    // store the bounding boxes
    geometryInfo.boundingBox = null;
    if ( geometry.boundingBox !== null ) {

      geometryInfo.boundingBox = geometry.boundingBox.clone();

    }

    geometryInfo.boundingSphere = null;
    if ( geometry.boundingSphere !== null ) {

      geometryInfo.boundingSphere = geometry.boundingSphere.clone();

    }

    this._visibilityChanged = true;
    return geometryId;

  }

  deleteGeometry( geometryId: number ): this {

    const geometryInfoList = this._geometryInfo;
    if ( geometryId >= geometryInfoList.length || geometryInfoList[ geometryId ]!.active === false ) {

      return this;

    }

    // delete any instances associated with this geometry
    const instanceInfo = this._instanceInfo;
    for ( let i = 0, l = instanceInfo.length; i < l; i ++ ) {

      if ( instanceInfo[ i ]!.active && instanceInfo[ i ]!.geometryIndex === geometryId ) {

        this.deleteInstance( i );

      }

    }

    geometryInfoList[ geometryId ]!.active = false;
    this._availableGeometryIds.push( geometryId );
    this._visibilityChanged = true;

    return this;

  }

  deleteInstance( instanceId: number ): this {

    this.validateInstanceId( instanceId );

    this._instanceInfo[ instanceId ]!.active = false;
    this._availableInstanceIds.push( instanceId );
    this._visibilityChanged = true;

    return this;

  }

  /**
   * Repacks the sub geometries in BatchedMesh to remove any unused space remaining from previously deleted geometry, freeing up space to add new geometry.
   */
  optimize(): this {

    // track the next indices to copy data to
    let nextVertexStart = 0;
    let nextIndexStart = 0;

    // Iterate over all geometry ranges in order sorted from earliest in the geometry buffer to latest
    // in the geometry buffer. Because draw range objects can be reused there is no guarantee of their order.
    const geometryInfoList = this._geometryInfo;
    const indices = geometryInfoList
      .map( ( e, i ) => i )
      .sort( ( a, b ) => {

        return geometryInfoList[ a ]!.vertexStart - geometryInfoList[ b ]!.vertexStart;

      } );

    const geometry = this.geometry;
    for ( let i = 0, l = geometryInfoList.length; i < l; i ++ ) {

      // if a geometry range is inactive then don't copy anything
      const index = indices[ i ]!;
      const geometryInfo = geometryInfoList[ index ]!;
      if ( geometryInfo.active === false ) {

        continue;

      }

      // if a geometry contains an index buffer then shift it, as well
      if ( geometry.index !== null ) {

        if ( geometryInfo.indexStart !== nextIndexStart ) {

          const { indexStart, vertexStart, reservedIndexCount } = geometryInfo;
          const index = geometry.index;
          const array = index.array as unknown as number[] & { copyWithin( target: number, start: number, end?: number ): unknown };

          // if a vertex range has moved, we need to shift the index values
          const elementDelta = nextVertexStart - vertexStart;
          for ( let j = indexStart; j < indexStart + reservedIndexCount; j ++ ) {

            array[ j ] = array[ j ]! + elementDelta;

          }

          array.copyWithin( nextIndexStart, indexStart, indexStart + reservedIndexCount );
          index.addUpdateRange( nextIndexStart, reservedIndexCount );
          index.needsUpdate = true;

          geometryInfo.indexStart = nextIndexStart;

        }

        nextIndexStart += geometryInfo.reservedIndexCount;

      }

      // if a geometry needs to be moved then copy attribute data to overwrite unused space
      if ( geometryInfo.vertexStart !== nextVertexStart ) {

        const { vertexStart, reservedVertexCount } = geometryInfo;
        const attributes = geometry.attributes;
        for ( const key in attributes ) {

          const attribute = attributes[ key ] as unknown as AttributeLike;
          const { array, itemSize } = attribute;
          array.copyWithin( nextVertexStart * itemSize, vertexStart * itemSize, ( vertexStart + reservedVertexCount ) * itemSize );
          attribute.addUpdateRange( nextVertexStart * itemSize, reservedVertexCount * itemSize );
          attribute.needsUpdate = true;

        }

        geometryInfo.vertexStart = nextVertexStart;

      }

      nextVertexStart += geometryInfo.reservedVertexCount;
      geometryInfo.start = geometry.index ? geometryInfo.indexStart : geometryInfo.vertexStart;

    }

    // update the next index and vertex starts
    this._nextIndexStart = nextIndexStart;
    this._nextVertexStart = nextVertexStart;
    this._visibilityChanged = true;

    return this;

  }

  getBoundingBoxAt( geometryId: number, target: Box3 ): Box3 | null {

    if ( geometryId >= this._geometryCount ) {

      return null;

    }

    // compute bounding box
    const geometry = this.geometry;
    const geometryInfo = this._geometryInfo[ geometryId ]!;
    if ( geometryInfo.boundingBox === null ) {

      const box = new Box3();

      const index = geometry.index;
      const position = geometry.attributes.position!;
      for ( let i = geometryInfo.start, l = geometryInfo.start + geometryInfo.count; i < l; i ++ ) {

        let iv = i;
        if ( index ) {

          iv = index.getX( iv );

        }

        box.expandByPoint( _vector.fromBufferAttribute( position, iv ) );

      }

      geometryInfo.boundingBox = box;

    }

    target.copy( geometryInfo.boundingBox );
    return target;

  }

  getBoundingSphereAt( geometryId: number, target: Sphere ): Sphere | null {

    if ( geometryId >= this._geometryCount ) {

      return null;

    }

    // compute bounding sphere
    const geometry = this.geometry;
    const geometryInfo = this._geometryInfo[ geometryId ]!;
    if ( geometryInfo.boundingSphere === null ) {

      const sphere = new Sphere();

      this.getBoundingBoxAt( geometryId, _box );
      _box.getCenter( sphere.center );

      const index = geometry.index;
      const position = geometry.attributes.position!;

      let maxRadiusSq = 0;
      for ( let i = geometryInfo.start, l = geometryInfo.start + geometryInfo.count; i < l; i ++ ) {

        let iv = i;
        if ( index ) {

          iv = index.getX( iv );

        }

        _vector.fromBufferAttribute( position, iv );
        maxRadiusSq = Math.max( maxRadiusSq, sphere.center.distanceToSquared( _vector ) );

      }

      sphere.radius = Math.sqrt( maxRadiusSq );
      geometryInfo.boundingSphere = sphere;

    }

    target.copy( geometryInfo.boundingSphere );
    return target;

  }

  setMatrixAt( instanceId: number, matrix: Matrix4 ): this {

    this.validateInstanceId( instanceId );

    const matricesTexture = this._matricesTexture;
    const matricesArray = this._matricesTexture.image.data as unknown as number[];
    matrix.toArray( matricesArray, instanceId * 16 );
    matricesTexture.needsUpdate = true;

    return this;

  }

  getMatrixAt( instanceId: number, matrix: Matrix4 ): Matrix4 {

    this.validateInstanceId( instanceId );

    return matrix.fromArray( this._matricesTexture.image.data as unknown as number[], instanceId * 16 );

  }

  setColorAt( instanceId: number, color: Color | Vector4 ): void;
  setColorAt( instanceId: number, color: Color | Vector4 ): this {

    this.validateInstanceId( instanceId );

    if ( this._colorsTexture === null ) {

      this._initColorsTexture();

    }

    color.toArray( this._colorsTexture!.image.data as unknown as number[], instanceId * 4 );
    this._colorsTexture!.needsUpdate = true;

    return this;

  }

  getColorAt( instanceId: number, color: Color ): Color;
  getColorAt( instanceId: number, color: Vector4 ): Vector4;
  getColorAt( instanceId: number, color: Color | Vector4 ): Color | Vector4;
  getColorAt( instanceId: number, color: Color | Vector4 ): Color | Vector4 {

    this.validateInstanceId( instanceId );

    if ( this._colorsTexture === null ) {

      if ( ( color as Vector4 ).isVector4 ) {

        return ( color as Vector4 ).set( 1, 1, 1, 1 );

      } else {

        return ( color as Color ).setRGB( 1, 1, 1 );

      }

    } else {

      return ( color as Color ).fromArray( this._colorsTexture.image.data as unknown as number[], instanceId * 4 );

    }

  }

  setVisibleAt( instanceId: number, visible: boolean ): this {

    this.validateInstanceId( instanceId );

    if ( this._instanceInfo[ instanceId ]!.visible === visible ) {

      return this;

    }

    this._instanceInfo[ instanceId ]!.visible = visible;
    this._visibilityChanged = true;

    return this;

  }

  getVisibleAt( instanceId: number ): boolean {

    this.validateInstanceId( instanceId );

    return this._instanceInfo[ instanceId ]!.visible;

  }

  setGeometryIdAt( instanceId: number, geometryId: number ): this {

    this.validateInstanceId( instanceId );
    this.validateGeometryId( geometryId );

    this._instanceInfo[ instanceId ]!.geometryIndex = geometryId;
    this._visibilityChanged = true;

    return this;

  }

  getGeometryIdAt( instanceId: number ): number {

    this.validateInstanceId( instanceId );

    return this._instanceInfo[ instanceId ]!.geometryIndex;

  }

  getGeometryRangeAt( geometryId: number, target: BatchedMeshGeometryRange = {} as BatchedMeshGeometryRange ): BatchedMeshGeometryRange {

    this.validateGeometryId( geometryId );

    const geometryInfo = this._geometryInfo[ geometryId ]!;
    target.vertexStart = geometryInfo.vertexStart;
    target.vertexCount = geometryInfo.vertexCount;
    target.reservedVertexCount = geometryInfo.reservedVertexCount;

    target.indexStart = geometryInfo.indexStart;
    target.indexCount = geometryInfo.indexCount;
    target.reservedIndexCount = geometryInfo.reservedIndexCount;

    target.start = geometryInfo.start;
    target.count = geometryInfo.count;

    return target;

  }

  setInstanceCount( maxInstanceCount: number ): void {

    // shrink the available instances as much as possible
    const availableInstanceIds = this._availableInstanceIds;
    const instanceInfo = this._instanceInfo;
    availableInstanceIds.sort( ascIdSort );
    while ( availableInstanceIds[ availableInstanceIds.length - 1 ] === instanceInfo.length - 1 ) {

      instanceInfo.pop();
      availableInstanceIds.pop();

    }

    // throw an error if it can't be shrunk to the desired size
    if ( maxInstanceCount < instanceInfo.length ) {

      throw new Error( `THREE.BatchedMesh: Instance ids outside the range ${ maxInstanceCount } are being used. Cannot shrink instance count.` );

    }

    // copy the multi draw counts
    const multiDrawCounts = new Int32Array( maxInstanceCount );
    const multiDrawStarts = new Int32Array( maxInstanceCount );
    copyArrayContents( this._multiDrawCounts, multiDrawCounts );
    copyArrayContents( this._multiDrawStarts, multiDrawStarts );

    this._multiDrawCounts = multiDrawCounts;
    this._multiDrawStarts = multiDrawStarts;

    // copy the merged draw counts
    const mergedDrawCounts = new Int32Array( maxInstanceCount );
    const mergedDrawStarts = new Int32Array( maxInstanceCount );
    const mergedDrawInstanceCounts = new Int32Array( maxInstanceCount );
    copyArrayContents( this._mergedDrawCounts, mergedDrawCounts );
    copyArrayContents( this._mergedDrawStarts, mergedDrawStarts );
    copyArrayContents( this._mergedDrawInstanceCounts, mergedDrawInstanceCounts );

    this._mergedDrawCounts = mergedDrawCounts;
    this._mergedDrawStarts = mergedDrawStarts;
    this._mergedDrawInstanceCounts = mergedDrawInstanceCounts;

    this._maxInstanceCount = maxInstanceCount;

    // update texture data for instance sampling
    const indirectTexture = this._indirectTexture;
    const matricesTexture = this._matricesTexture;
    const colorsTexture = this._colorsTexture;

    indirectTexture.dispose();
    this._initIndirectTexture();
    copyArrayContents( indirectTexture.image.data as unknown as ArrayContents, this._indirectTexture.image.data as unknown as ArrayContents );

    matricesTexture.dispose();
    this._initMatricesTexture();
    copyArrayContents( matricesTexture.image.data as unknown as ArrayContents, this._matricesTexture.image.data as unknown as ArrayContents );

    if ( colorsTexture ) {

      colorsTexture.dispose();
      this._initColorsTexture();
      copyArrayContents( colorsTexture.image.data as unknown as ArrayContents, this._colorsTexture!.image.data as unknown as ArrayContents );

    }

    if ( this._previousMatricesTexture !== null ) {

      this._previousMatricesTexture.dispose();
      this._previousMatricesTexture = null;

    }

  }

  setGeometrySize( maxVertexCount: number, maxIndexCount: number ): void {

    // Check if we can shrink to the requested vertex attribute size
    const validRanges = [ ...this._geometryInfo ].filter( info => info.active );
    const requiredVertexLength = Math.max( ...validRanges.map( range => range.vertexStart + range.reservedVertexCount ) );
    if ( requiredVertexLength > maxVertexCount ) {

      throw new Error( `THREE.BatchedMesh: Geometry vertex values are being used outside the range ${ maxVertexCount }. Cannot shrink further.` );

    }

    // Check if we can shrink to the requested index attribute size
    if ( this.geometry.index ) {

      const requiredIndexLength = Math.max( ...validRanges.map( range => range.indexStart + range.reservedIndexCount ) );
      if ( requiredIndexLength > maxIndexCount ) {

        throw new Error( `THREE.BatchedMesh: Geometry index values are being used outside the range ${ maxIndexCount }. Cannot shrink further.` );

      }

    }

    //

    // dispose of the previous geometry
    const oldGeometry = this.geometry;
    oldGeometry.dispose();

    // recreate the geometry needed based on the previous variant
    this._maxVertexCount = maxVertexCount;
    this._maxIndexCount = maxIndexCount;

    if ( this._geometryInitialized ) {

      this._geometryInitialized = false;
      this.geometry = new BufferGeometry();
      this._initializeGeometry( oldGeometry );

    }

    // copy data from the previous geometry
    const geometry = this.geometry;
    if ( oldGeometry.index ) {

      copyArrayContents( oldGeometry.index.array as unknown as ArrayContents, geometry.index!.array as unknown as ArrayContents );

    }

    for ( const key in oldGeometry.attributes ) {

      copyArrayContents( oldGeometry.attributes[ key ]!.array as unknown as ArrayContents, geometry.attributes[ key ]!.array as unknown as ArrayContents );

    }

    this._visibilityChanged = true;

  }

  override raycast( raycaster: Raycaster, intersects: Intersection[] ): void {

    const instanceInfo = this._instanceInfo;
    const geometryInfoList = this._geometryInfo;
    const matrixWorld = this.matrixWorld;
    const batchGeometry = this.geometry;

    // iterate over each geometry
    _mesh.material = this.material as never;
    _mesh.geometry.index = batchGeometry.index;
    _mesh.geometry.attributes = batchGeometry.attributes;
    if ( _mesh.geometry.boundingBox === null ) {

      _mesh.geometry.boundingBox = new Box3();

    }

    if ( _mesh.geometry.boundingSphere === null ) {

      _mesh.geometry.boundingSphere = new Sphere();

    }

    for ( let i = 0, l = instanceInfo.length; i < l; i ++ ) {

      if ( ! instanceInfo[ i ]!.visible || ! instanceInfo[ i ]!.active ) {

        continue;

      }

      const geometryId = instanceInfo[ i ]!.geometryIndex;
      const geometryInfo = geometryInfoList[ geometryId ]!;
      _mesh.geometry.setDrawRange( geometryInfo.start, geometryInfo.count );

      // get the intersects
      this.getMatrixAt( i, _mesh.matrixWorld ).premultiply( matrixWorld );
      this.getBoundingBoxAt( geometryId, _mesh.geometry.boundingBox );
      this.getBoundingSphereAt( geometryId, _mesh.geometry.boundingSphere );
      _mesh.raycast( raycaster, _batchIntersects );

      // add batch id to the intersects
      for ( let j = 0, l = _batchIntersects.length; j < l; j ++ ) {

        const intersect = _batchIntersects[ j ]!;
        intersect.object = this;
        intersect.batchId = i;
        intersects.push( intersect );

      }

      _batchIntersects.length = 0;

    }

    _mesh.material = null as never;
    _mesh.geometry.index = null;
    _mesh.geometry.attributes = {};
    _mesh.geometry.setDrawRange( 0, Infinity );

  }

  override copy( source: BatchedMesh ): this {

    super.copy( source );

    this.geometry = source.geometry.clone();
    this.perObjectFrustumCulled = source.perObjectFrustumCulled;
    this.sortObjects = source.sortObjects;
    this.boundingBox = source.boundingBox !== null ? source.boundingBox.clone() : null;
    this.boundingSphere = source.boundingSphere !== null ? source.boundingSphere.clone() : null;

    this._geometryInfo = source._geometryInfo.map( info => ( {
      ...info,

      boundingBox: info.boundingBox !== null ? info.boundingBox.clone() : null,
      boundingSphere: info.boundingSphere !== null ? info.boundingSphere.clone() : null,
    } ) );
    this._instanceInfo = source._instanceInfo.map( info => ( { ...info } ) );

    this._availableInstanceIds = source._availableInstanceIds.slice();
    this._availableGeometryIds = source._availableGeometryIds.slice();

    this._nextIndexStart = source._nextIndexStart;
    this._nextVertexStart = source._nextVertexStart;
    this._geometryCount = source._geometryCount;

    this._maxInstanceCount = source._maxInstanceCount;
    this._maxVertexCount = source._maxVertexCount;
    this._maxIndexCount = source._maxIndexCount;

    this._geometryInitialized = source._geometryInitialized;

    this._multiDrawCounts = source._multiDrawCounts.slice();
    this._multiDrawStarts = source._multiDrawStarts.slice();
    this._multiDrawBytesPerElement = source._multiDrawBytesPerElement;

    this._mergedDrawCounts = source._mergedDrawCounts.slice();
    this._mergedDrawStarts = source._mergedDrawStarts.slice();
    this._mergedDrawInstanceCounts = source._mergedDrawInstanceCounts.slice();

    this._indirectTexture = source._indirectTexture.clone();
    this._indirectTexture.image.data = ( this._indirectTexture.image.data as Uint32Array ).slice();

    this._matricesTexture = source._matricesTexture.clone();
    this._matricesTexture.image.data = ( this._matricesTexture.image.data as Float32Array ).slice();

    if ( source._colorsTexture !== null ) {

      this._colorsTexture = source._colorsTexture.clone();
      this._colorsTexture.image.data = ( this._colorsTexture.image.data as Float32Array ).slice();

    } else {

      this._colorsTexture = null;

    }

    return this;

  }

  /**
   * Frees the GPU-related resources allocated by this instance. Call this method whenever this instance is no longer used in your app.
   */
  override dispose(): void {

    // Assuming the geometry is not shared with other meshes
    super.dispose();
    this.geometry.dispose();

    this._matricesTexture.dispose();
    this._matricesTexture = null as unknown as DataTexture;

    this._indirectTexture.dispose();
    this._indirectTexture = null as unknown as DataTexture;

    if ( this._colorsTexture !== null ) {

      this._colorsTexture.dispose();
      this._colorsTexture = null;

    }

    if ( this._previousMatricesTexture !== null ) {

      this._previousMatricesTexture.dispose();
      this._previousMatricesTexture = null;

    }

  }

  /** Computes the multi-draw ranges (and the indirect instance order) for the camera, culling and sorting per instance as configured. */
  _updateDrawParameters( camera: Camera, geometry: BufferGeometry, material: BatchedDrawMaterialLike, drawFormat: 'multiDraw' | 'merged' = 'multiDraw' ): void {

    if ( ! this._visibilityChanged && ! this.perObjectFrustumCulled && ! this.sortObjects ) {

      return;

    }

    const index = geometry.getIndex();
    let bytesPerElement = index === null ? 1 : ( index.array as unknown as { BYTES_PER_ELEMENT: number } ).BYTES_PER_ELEMENT;
    let multiDrawMultiplier = 1;
    if ( material.wireframe ) {

      multiDrawMultiplier = 2;
      bytesPerElement = geometry.attributes.position!.count > 65535 ? 4 : 2;

    }

    const instanceInfo = this._instanceInfo;
    const multiDrawStarts = this._multiDrawStarts;
    const multiDrawCounts = this._multiDrawCounts;
    const mergedDrawStarts = this._mergedDrawStarts;
    const mergedDrawCounts = this._mergedDrawCounts;
    const mergedDrawInstanceCounts = this._mergedDrawInstanceCounts;
    const geometryInfoList = this._geometryInfo;
    const perObjectFrustumCulled = this.perObjectFrustumCulled;
    const indirectTexture = this._indirectTexture;
    const indirectArray = indirectTexture.image.data as unknown as Uint32Array;

    const frustum = ( camera as { isArrayCamera?: boolean } ).isArrayCamera ? _frustumArray : _frustum;

    // prepare the frustum in the local frame
    if ( perObjectFrustumCulled ) {

      if ( ( camera as { isArrayCamera?: boolean } ).isArrayCamera ) {

        _frustumArray.setFromArrayCamera( camera as never );

      } else {

        _matrix
          .multiplyMatrices( camera.projectionMatrix, camera.matrixWorldInverse )
          .multiply( this.matrixWorld );

        _frustum.setFromProjectionMatrix(
          _matrix,
          camera.coordinateSystem,
          camera.reversedDepth
        );

      }

    }

    let multiDrawCount = 0;
    let mergedDrawCount = 0;
    if ( this.sortObjects ) {

      // get the camera position in the local frame
      _matrix.copy( this.matrixWorld ).invert();
      _cameraPosition.setFromMatrixPosition( camera.matrixWorld ).applyMatrix4( _matrix );
      _forward.set( 0, 0, - 1 ).transformDirection( camera.matrixWorld ).transformDirection( _matrix );

      for ( let i = 0, l = instanceInfo.length; i < l; i ++ ) {

        if ( instanceInfo[ i ]!.visible && instanceInfo[ i ]!.active ) {

          const geometryId = instanceInfo[ i ]!.geometryIndex;

          // get the bounds in world space
          this.getMatrixAt( i, _matrix );
          this.getBoundingSphereAt( geometryId, _sphere )!.applyMatrix4( _matrix );

          // determine whether the batched geometry is within the frustum
          let culled = false;
          if ( perObjectFrustumCulled ) {

            culled = ! frustum.intersectsSphere( _sphere );

          }

          if ( ! culled ) {

            // get the distance from camera used for sorting
            const geometryInfo = geometryInfoList[ geometryId ]!;
            const z = _temp.subVectors( _sphere.center, _cameraPosition ).dot( _forward );
            _renderList.push( geometryInfo.start, geometryInfo.count, z, i );

          }

        }

      }

      // Sort the draw ranges and prep for rendering
      const list = _renderList.list;
      const customSort = this.customSort;
      if ( customSort === null ) {

        list.sort( material.transparent ? sortTransparent : sortOpaque );

      } else {

        customSort.call( this, list, camera );

      }

      for ( let i = 0, l = list.length; i < l; i ++ ) {

        const item = list[ i ]!;

        const start = item.start * bytesPerElement * multiDrawMultiplier;
        const count = item.count * multiDrawMultiplier;

        if ( drawFormat === 'merged' ) {

          if ( mergedDrawCount > 0 && mergedDrawStarts[ mergedDrawCount - 1 ] === start && mergedDrawCounts[ mergedDrawCount - 1 ] === count ) {

            mergedDrawInstanceCounts[ mergedDrawCount - 1 ] = mergedDrawInstanceCounts[ mergedDrawCount - 1 ]! + 1;

          } else {

            mergedDrawStarts[ mergedDrawCount ] = start;
            mergedDrawCounts[ mergedDrawCount ] = count;
            mergedDrawInstanceCounts[ mergedDrawCount ] = 1;
            mergedDrawCount ++;

          }

        } else {

          multiDrawStarts[ multiDrawCount ] = start;
          multiDrawCounts[ multiDrawCount ] = count;

        }

        indirectArray[ multiDrawCount ] = item.index;
        multiDrawCount ++;

      }

      _renderList.reset();

    } else {

      for ( let i = 0, l = instanceInfo.length; i < l; i ++ ) {

        if ( instanceInfo[ i ]!.visible && instanceInfo[ i ]!.active ) {

          const geometryId = instanceInfo[ i ]!.geometryIndex;

          // determine whether the batched geometry is within the frustum
          let culled = false;
          if ( perObjectFrustumCulled ) {

            // get the bounds in world space
            this.getMatrixAt( i, _matrix );
            this.getBoundingSphereAt( geometryId, _sphere )!.applyMatrix4( _matrix );
            culled = ! frustum.intersectsSphere( _sphere );

          }

          if ( ! culled ) {

            const geometryInfo = geometryInfoList[ geometryId ]!;
            const start = geometryInfo.start * bytesPerElement * multiDrawMultiplier;
            const count = geometryInfo.count * multiDrawMultiplier;

            if ( drawFormat === 'merged' ) {

              if ( mergedDrawCount > 0 && mergedDrawStarts[ mergedDrawCount - 1 ] === start && mergedDrawCounts[ mergedDrawCount - 1 ] === count ) {

                mergedDrawInstanceCounts[ mergedDrawCount - 1 ] = mergedDrawInstanceCounts[ mergedDrawCount - 1 ]! + 1;

              } else {

                mergedDrawStarts[ mergedDrawCount ] = start;
                mergedDrawCounts[ mergedDrawCount ] = count;
                mergedDrawInstanceCounts[ mergedDrawCount ] = 1;
                mergedDrawCount ++;

              }

            } else {

              multiDrawStarts[ multiDrawCount ] = start;
              multiDrawCounts[ multiDrawCount ] = count;

            }

            indirectArray[ multiDrawCount ] = i;
            multiDrawCount ++;

          }

        }

      }

    }

    indirectTexture.needsUpdate = true;
    this._multiDrawCount = multiDrawCount;
    this._mergedDrawCount = mergedDrawCount;
    this._multiDrawBytesPerElement = bytesPerElement;
    this._visibilityChanged = false;

  }

  override onBeforeRender( renderer: BatchedRendererLike, scene: unknown, camera: Camera, geometry: BufferGeometry, material: BatchedDrawMaterialLike, group?: unknown ): void;
  override onBeforeRender( renderer: BatchedRendererLike, scene: unknown, camera: Camera, geometry: BufferGeometry, material: BatchedDrawMaterialLike/*, _group*/ ): void {

    // the WebGPU renderer culls and sorts on its own; it only needs the indirect texture re-uploaded
    if ( renderer.isWebGPURenderer === true ) {

      if ( this._visibilityChanged || this.perObjectFrustumCulled || this.sortObjects ) {

        this._indirectTexture.needsUpdate = true;

      }

    } else {

      this._updateDrawParameters( camera, geometry, material );

    }

  }

  override onBeforeShadow( renderer: BatchedRendererLike, object: unknown, camera: Camera, shadowCamera: Camera, geometry: BufferGeometry, depthMaterial: BatchedDrawMaterialLike, group?: unknown ): void;
  override onBeforeShadow( renderer: BatchedRendererLike, object: unknown, camera: Camera, shadowCamera: Camera, geometry: BufferGeometry, depthMaterial: BatchedDrawMaterialLike/* , group */ ): void {

    if ( renderer.isWebGPURenderer !== true ) {

      this._updateDrawParameters( shadowCamera, geometry, depthMaterial );

    }

  }

}
