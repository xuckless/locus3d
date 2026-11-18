// Geometry as buffers: index, named attributes, morph targets, groups, draw range and bounds; behaviour-identical to
// three.js BufferGeometry. Translated from three.js r187 src/core/BufferGeometry.js
// Locus-only: `index`, `attributes`, `groups` and `drawRange.start`/`count` are own accessors so that a change reaches
// the engine record of a rendered geometry (core/geometry-binding.ts); values, enumerability and key order are three's.

import { Vector3 } from '../math/Vector3.ts';
import { Vector2 } from '../math/Vector2.ts';
import { Box3 } from '../math/Box3.ts';
import { EventDispatcher } from './EventDispatcher.ts';
import { BufferAttribute, Float32BufferAttribute, Uint16BufferAttribute, Uint32BufferAttribute } from './BufferAttribute.ts';
import type { BufferAttributeJSON } from './BufferAttribute.ts';
import { Sphere } from '../math/Sphere.ts';
import { Object3D } from './Object3D.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Matrix3 } from '../math/Matrix3.ts';
import type { Quaternion } from '../math/Quaternion.ts';
import { generateUUID } from '../math/MathUtils.ts';
import type { TypedArray } from '../math/MathInterfaces.ts';
import { arrayNeedsUint32, warn, error } from '../utils.ts';
import type { GLBufferAttribute } from './GLBufferAttribute.ts';
import type { InterleavedBufferAttribute } from './InterleavedBufferAttribute.ts';
import { createDrawRange, defineGeometryField, geometryChanged } from './geometry-binding.ts';

/** Attribute types a geometry may hold. */
export type NormalBufferAttributes = Record<string, BufferAttribute | InterleavedBufferAttribute>;
export type NormalOrGLBufferAttributes = Record<string, BufferAttribute | InterleavedBufferAttribute | GLBufferAttribute>;

/** One draw call's slice of the index (or vertices), with the material it uses from a material array. */
export interface GeometryGroup {
  start: number;
  count: number;
  materialIndex?: number | undefined;
}

export interface BufferGeometryEventMap {
  dispose: {};
}

/** What `toJSON` returns. */
export interface BufferGeometryJSON {
  metadata?: { version: number; type: string; generator: string };
  uuid: string;
  type: string;
  name?: string;
  userData?: Record<string, unknown>;
  data?: {
    attributes: Record<string, BufferAttributeJSON>;
    index?: { type: string; array: number[] };
    morphAttributes?: Record<string, BufferAttributeJSON[]>;
    morphTargetsRelative?: boolean;
    groups?: GeometryGroup[];
    boundingSphere?: { center: [ number, number, number ]; radius: number };
    interleavedBuffers?: Record<string, unknown>;
    arrayBuffers?: Record<string, unknown>;
  };
}

type MorphAttributes = Record<string, Array<BufferAttribute | InterleavedBufferAttribute>>;
/** What the vertex helpers read and write (every attribute class but GLBufferAttribute has these). */
type VertexAttribute = BufferAttribute | InterleavedBufferAttribute;

let _id = 0;

const _m1 = /*@__PURE__*/ new Matrix4();
const _obj = /*@__PURE__*/ new Object3D();
const _offset = /*@__PURE__*/ new Vector3();
const _box = /*@__PURE__*/ new Box3();
const _boxMorphTargets = /*@__PURE__*/ new Box3();
const _vector = /*@__PURE__*/ new Vector3();

export class BufferGeometry<
  Attributes extends NormalOrGLBufferAttributes = NormalBufferAttributes,
  TEventMap extends BufferGeometryEventMap = BufferGeometryEventMap,
> extends EventDispatcher<TEventMap> {

  declare readonly isBufferGeometry: true;
  declare readonly id: number;
  declare uuid: string;
  declare name: string;
  declare type: string;
  declare index: BufferAttribute | null;
  // `any`: @types/three types it as the WebGPU-only IndirectStorageBufferAttribute (pinned in geometry-types.test.ts).
  declare indirect: any;
  declare indirectOffset: number | number[];
  declare attributes: Attributes;
  declare morphAttributes: MorphAttributes;
  declare morphTargetsRelative: boolean;
  declare groups: GeometryGroup[];
  declare boundingBox: Box3 | null;
  declare boundingSphere: Sphere | null;
  declare drawRange: { start: number; count: number };
  declare userData: Record<string, any>;
  /** @internal Set by the transform methods; toJSON then stops serializing `parameters` (three's private field). */
  declare _transformed?: boolean;
  /** Constructor parameters of the built-in geometries (absent on a plain BufferGeometry). */
  declare parameters?: Record<string, unknown>;
  constructor() {

    super();

    ( this as { isBufferGeometry: boolean } ).isBufferGeometry = true;

    Object.defineProperty( this, 'id', { value: _id ++ } );

    this.uuid = generateUUID();

    this.name = '';
    this.type = 'BufferGeometry';

    defineGeometryField( this, 'index', null );
    this.indirect = null;
    this.indirectOffset = 0;

    defineGeometryField( this, 'attributes', {} );

    this.morphAttributes = {};
    this.morphTargetsRelative = false;

    defineGeometryField( this, 'groups', [] );

    this.boundingBox = null;
    this.boundingSphere = null;

    this.drawRange = createDrawRange( this );

    this.userData = {};

    this._transformed = false;

  }

  getIndex(): BufferAttribute | null {

    return this.index;

  }

  setIndex( index: BufferAttribute | number[] | null ): this {

    if ( Array.isArray( index ) ) {

      this.index = new ( arrayNeedsUint32( index ) ? Uint32BufferAttribute : Uint16BufferAttribute )( index, 1 );

    } else {

      this.index = index;

    }

    return this;

  }

  setIndirect( indirect: any, indirectOffset: number | number[] = 0 ): this {

    this.indirect = indirect;
    this.indirectOffset = indirectOffset;

    return this;

  }

  getIndirect(): any {

    return this.indirect;

  }

  getAttribute<K extends keyof Attributes>( name: K ): Attributes[ K ] {

    return this.attributes[ name ];

  }

  setAttribute<K extends keyof Attributes>( name: K, attribute: Attributes[ K ] ): this {

    this.attributes[ name ] = attribute;
    geometryChanged( this );

    return this;

  }

  deleteAttribute( name: keyof Attributes ): this {

    delete this.attributes[ name ];
    geometryChanged( this );

    return this;

  }

  hasAttribute( name: keyof Attributes ): boolean {

    return this.attributes[ name ] !== undefined;

  }

  addGroup( start: number, count: number, materialIndex = 0 ): void {

    this.groups.push( {

      start: start,
      count: count,
      materialIndex: materialIndex

    } );
    geometryChanged( this );

  }

  clearGroups(): void {

    this.groups = [];

  }

  setDrawRange( start: number, count: number ): void {

    this.drawRange.start = start;
    this.drawRange.count = count;

  }

  applyMatrix4( matrix: Matrix4 ): this {

    const position = this.attributes.position as VertexAttribute | undefined;

    if ( position !== undefined ) {

      position.applyMatrix4( matrix );

      position.needsUpdate = true;

    }

    const normal = this.attributes.normal as VertexAttribute | undefined;

    if ( normal !== undefined ) {

      const normalMatrix = new Matrix3().getNormalMatrix( matrix );

      normal.applyNormalMatrix( normalMatrix );

      normal.needsUpdate = true;

    }

    const tangent = this.attributes.tangent as VertexAttribute | undefined;

    if ( tangent !== undefined ) {

      tangent.transformDirection( matrix );

      tangent.needsUpdate = true;

    }

    if ( this.boundingBox !== null ) {

      this.computeBoundingBox();

    }

    if ( this.boundingSphere !== null ) {

      this.computeBoundingSphere();

    }

    this._transformed = true;

    return this;

  }

  applyQuaternion( q: Quaternion ): this {

    _m1.makeRotationFromQuaternion( q );

    this.applyMatrix4( _m1 );

    return this;

  }

  rotateX( angle: number ): this {

    // rotate geometry around world x-axis

    _m1.makeRotationX( angle );

    this.applyMatrix4( _m1 );

    return this;

  }

  rotateY( angle: number ): this {

    // rotate geometry around world y-axis

    _m1.makeRotationY( angle );

    this.applyMatrix4( _m1 );

    return this;

  }

  rotateZ( angle: number ): this {

    // rotate geometry around world z-axis

    _m1.makeRotationZ( angle );

    this.applyMatrix4( _m1 );

    return this;

  }

  translate( x: number, y: number, z: number ): this {

    // translate geometry

    _m1.makeTranslation( x, y, z );

    this.applyMatrix4( _m1 );

    return this;

  }

  scale( x: number, y: number, z: number ): this {

    // scale geometry

    _m1.makeScale( x, y, z );

    this.applyMatrix4( _m1 );

    return this;

  }

  lookAt( vector: Vector3 ): this {

    _obj.lookAt( vector );

    _obj.updateMatrix();

    this.applyMatrix4( _obj.matrix );

    return this;

  }

  center(): this {

    this.computeBoundingBox();

    this.boundingBox!.getCenter( _offset ).negate();

    this.translate( _offset.x, _offset.y, _offset.z );

    return this;

  }

  setFromPoints( points: ReadonlyArray<{ x: number; y: number; z?: number }> ): this {

    const positionAttribute = this.getAttribute( 'position' ) as VertexAttribute | undefined;

    if ( positionAttribute === undefined ) {

      const position: number[] = [];

      for ( let i = 0, l = points.length; i < l; i ++ ) {

        const point = points[ i ]!;
        position.push( point.x, point.y, point.z || 0 );

      }

      this.setAttribute( 'position', new Float32BufferAttribute( position, 3 ) as Attributes[ 'position' ] );

    } else {

      const l = Math.min( points.length, positionAttribute.count ); // make sure data do not exceed buffer size

      for ( let i = 0; i < l; i ++ ) {

        const point = points[ i ]!;
        positionAttribute.setXYZ( i, point.x, point.y, point.z || 0 );

      }

      if ( points.length > positionAttribute.count ) {

        warn( 'BufferGeometry: Buffer size too small for points data. Use .dispose() and create a new geometry.' );

      }

      positionAttribute.needsUpdate = true;

    }

    return this;

  }

  computeBoundingBox(): void {

    if ( this.boundingBox === null ) {

      this.boundingBox = new Box3();

    }

    const position = this.attributes.position;
    const morphAttributesPosition = this.morphAttributes.position;

    if ( position && ( position as GLBufferAttribute ).isGLBufferAttribute ) {

      error( 'BufferGeometry.computeBoundingBox(): GLBufferAttribute requires a manual bounding box.', this );

      this.boundingBox.set(
        new Vector3( - Infinity, - Infinity, - Infinity ),
        new Vector3( + Infinity, + Infinity, + Infinity )
      );

      return;

    }

    if ( position !== undefined ) {

      this.boundingBox.setFromBufferAttribute( position as VertexAttribute );

      // process morph attributes if present

      if ( morphAttributesPosition ) {

        for ( let i = 0, il = morphAttributesPosition.length; i < il; i ++ ) {

          const morphAttribute = morphAttributesPosition[ i ]!;
          _box.setFromBufferAttribute( morphAttribute );

          if ( this.morphTargetsRelative ) {

            _vector.addVectors( this.boundingBox.min, _box.min );
            this.boundingBox.expandByPoint( _vector );

            _vector.addVectors( this.boundingBox.max, _box.max );
            this.boundingBox.expandByPoint( _vector );

          } else {

            this.boundingBox.expandByPoint( _box.min );
            this.boundingBox.expandByPoint( _box.max );

          }

        }

      }

    } else {

      this.boundingBox.makeEmpty();

    }

    if ( isNaN( this.boundingBox.min.x ) || isNaN( this.boundingBox.min.y ) || isNaN( this.boundingBox.min.z ) ) {

      error( 'BufferGeometry.computeBoundingBox(): Computed min/max have NaN values. The "position" attribute is likely to have NaN values.', this );

    }

  }

  computeBoundingSphere(): void {

    if ( this.boundingSphere === null ) {

      this.boundingSphere = new Sphere();

    }

    const position = this.attributes.position;
    const morphAttributesPosition = this.morphAttributes.position;

    if ( position && ( position as GLBufferAttribute ).isGLBufferAttribute ) {

      error( 'BufferGeometry.computeBoundingSphere(): GLBufferAttribute requires a manual bounding sphere.', this );

      this.boundingSphere.set( new Vector3(), Infinity );

      return;

    }

    if ( position ) {

      const vertices = position as VertexAttribute;

      // first, find the center of the bounding sphere

      const center = this.boundingSphere.center;

      _box.setFromBufferAttribute( vertices );

      // process morph attributes if present

      if ( morphAttributesPosition ) {

        for ( let i = 0, il = morphAttributesPosition.length; i < il; i ++ ) {

          const morphAttribute = morphAttributesPosition[ i ]!;
          _boxMorphTargets.setFromBufferAttribute( morphAttribute );

          if ( this.morphTargetsRelative ) {

            _vector.addVectors( _box.min, _boxMorphTargets.min );
            _box.expandByPoint( _vector );

            _vector.addVectors( _box.max, _boxMorphTargets.max );
            _box.expandByPoint( _vector );

          } else {

            _box.expandByPoint( _boxMorphTargets.min );
            _box.expandByPoint( _boxMorphTargets.max );

          }

        }

      }

      _box.getCenter( center );

      // second, try to find a boundingSphere with a radius smaller than the
      // boundingSphere of the boundingBox: sqrt(3) smaller in the best case

      let maxRadiusSq = 0;

      for ( let i = 0, il = vertices.count; i < il; i ++ ) {

        _vector.fromBufferAttribute( vertices, i );

        maxRadiusSq = Math.max( maxRadiusSq, center.distanceToSquared( _vector ) );

      }

      // process morph attributes if present

      if ( morphAttributesPosition ) {

        for ( let i = 0, il = morphAttributesPosition.length; i < il; i ++ ) {

          const morphAttribute = morphAttributesPosition[ i ]!;
          const morphTargetsRelative = this.morphTargetsRelative;

          for ( let j = 0, jl = morphAttribute.count; j < jl; j ++ ) {

            _vector.fromBufferAttribute( morphAttribute, j );

            if ( morphTargetsRelative ) {

              _offset.fromBufferAttribute( vertices, j );
              _vector.add( _offset );

            }

            maxRadiusSq = Math.max( maxRadiusSq, center.distanceToSquared( _vector ) );

          }

        }

      }

      this.boundingSphere.radius = Math.sqrt( maxRadiusSq );

      if ( isNaN( this.boundingSphere.radius ) ) {

        error( 'BufferGeometry.computeBoundingSphere(): Computed radius is NaN. The "position" attribute is likely to have NaN values.', this );

      }

    }

  }

  computeTangents(): void {

    const index = this.index;
    const attributes = this.attributes as unknown as Record<string, VertexAttribute | undefined>;

    // based on http://www.terathon.com/code/tangent.html
    // (per vertex tangents)

    if ( index === null ||
       attributes.position === undefined ||
       attributes.normal === undefined ||
       attributes.uv === undefined ) {

      error( 'BufferGeometry: .computeTangents() failed. Missing required attributes (index, position, normal or uv)' );
      return;

    }

    const positionAttribute = attributes.position;
    const normalAttribute = attributes.normal;
    const uvAttribute = attributes.uv;

    let tangentAttribute = this.getAttribute( 'tangent' ) as VertexAttribute | undefined;

    if ( tangentAttribute === undefined || tangentAttribute.count !== positionAttribute.count ) {

      tangentAttribute = new BufferAttribute( new Float32Array( 4 * positionAttribute.count ), 4 );

      this.setAttribute( 'tangent', tangentAttribute as Attributes[ 'tangent' ] );

    }

    const tangents = tangentAttribute;

    const tan1: Vector3[] = [], tan2: Vector3[] = [];
    const used = new Uint8Array( positionAttribute.count );

    for ( let i = 0; i < positionAttribute.count; i ++ ) {

      tan1[ i ] = new Vector3();
      tan2[ i ] = new Vector3();

    }

    const vA = new Vector3(),
      vB = new Vector3(),
      vC = new Vector3(),

      uvA = new Vector2(),
      uvB = new Vector2(),
      uvC = new Vector2(),

      sdir = new Vector3(),
      tdir = new Vector3();

    function handleTriangle( a: number, b: number, c: number ) {

      used[ a ] = used[ b ] = used[ c ] = 1;

      vA.fromBufferAttribute( positionAttribute, a );
      vB.fromBufferAttribute( positionAttribute, b );
      vC.fromBufferAttribute( positionAttribute, c );

      uvA.fromBufferAttribute( uvAttribute, a );
      uvB.fromBufferAttribute( uvAttribute, b );
      uvC.fromBufferAttribute( uvAttribute, c );

      vB.sub( vA );
      vC.sub( vA );

      uvB.sub( uvA );
      uvC.sub( uvA );

      const r = 1.0 / ( uvB.x * uvC.y - uvC.x * uvB.y );

      // silently ignore degenerate uv triangles having coincident or colinear vertices

      if ( ! isFinite( r ) ) return;

      sdir.copy( vB ).multiplyScalar( uvC.y ).addScaledVector( vC, - uvB.y ).multiplyScalar( r );
      tdir.copy( vC ).multiplyScalar( uvB.x ).addScaledVector( vB, - uvC.x ).multiplyScalar( r );

      tan1[ a ]!.add( sdir );
      tan1[ b ]!.add( sdir );
      tan1[ c ]!.add( sdir );

      tan2[ a ]!.add( tdir );
      tan2[ b ]!.add( tdir );
      tan2[ c ]!.add( tdir );

    }

    let groups: GeometryGroup[] = this.groups;

    if ( groups.length === 0 ) {

      groups = [ {
        start: 0,
        count: index.count
      } ];

    }

    for ( let i = 0, il = groups.length; i < il; ++ i ) {

      const group = groups[ i ]!;

      const start = group.start;
      const count = group.count;

      for ( let j = start, jl = start + count; j < jl; j += 3 ) {

        handleTriangle(
          index.getX( j + 0 ),
          index.getX( j + 1 ),
          index.getX( j + 2 )
        );

      }

    }

    const tmp = new Vector3(), tmp2 = new Vector3();
    const n = new Vector3(), n2 = new Vector3();

    function handleVertex( v: number ) {

      n.fromBufferAttribute( normalAttribute, v );
      n2.copy( n );

      const t = tan1[ v ]!;

      // Gram-Schmidt orthogonalize

      tmp.copy( t );
      tmp.sub( n.multiplyScalar( n.dot( t ) ) ).normalize();

      // Calculate handedness

      tmp2.crossVectors( n2, t );
      const test = tmp2.dot( tan2[ v ]! );
      const w = ( test < 0.0 ) ? - 1.0 : 1.0;

      tangents.setXYZW( v, tmp.x, tmp.y, tmp.z, w );

    }

    for ( let i = 0, il = positionAttribute.count; i < il; ++ i ) {

      if ( used[ i ] ) handleVertex( i );

    }

    this._transformed = true;

  }

  computeVertexNormals(): void {

    const index = this.index;
    const positionAttribute = this.getAttribute( 'position' ) as VertexAttribute | undefined;

    if ( positionAttribute !== undefined ) {

      let normalAttribute = this.getAttribute( 'normal' ) as VertexAttribute | undefined;

      if ( normalAttribute === undefined || normalAttribute.count !== positionAttribute.count ) {

        normalAttribute = new BufferAttribute( new Float32Array( positionAttribute.count * 3 ), 3 );
        this.setAttribute( 'normal', normalAttribute as Attributes[ 'normal' ] );

      } else {

        // reset existing normals to zero

        for ( let i = 0, il = normalAttribute.count; i < il; i ++ ) {

          normalAttribute.setXYZ( i, 0, 0, 0 );

        }

      }

      const pA = new Vector3(), pB = new Vector3(), pC = new Vector3();
      const nA = new Vector3(), nB = new Vector3(), nC = new Vector3();
      const cb = new Vector3(), ab = new Vector3();

      // indexed elements

      if ( index ) {

        for ( let i = 0, il = index.count; i < il; i += 3 ) {

          const vA = index.getX( i + 0 );
          const vB = index.getX( i + 1 );
          const vC = index.getX( i + 2 );

          pA.fromBufferAttribute( positionAttribute, vA );
          pB.fromBufferAttribute( positionAttribute, vB );
          pC.fromBufferAttribute( positionAttribute, vC );

          cb.subVectors( pC, pB );
          ab.subVectors( pA, pB );
          cb.cross( ab );

          nA.fromBufferAttribute( normalAttribute, vA );
          nB.fromBufferAttribute( normalAttribute, vB );
          nC.fromBufferAttribute( normalAttribute, vC );

          nA.add( cb );
          nB.add( cb );
          nC.add( cb );

          normalAttribute.setXYZ( vA, nA.x, nA.y, nA.z );
          normalAttribute.setXYZ( vB, nB.x, nB.y, nB.z );
          normalAttribute.setXYZ( vC, nC.x, nC.y, nC.z );

        }

      } else {

        // non-indexed elements (unconnected triangle soup)

        for ( let i = 0, il = positionAttribute.count; i < il; i += 3 ) {

          pA.fromBufferAttribute( positionAttribute, i + 0 );
          pB.fromBufferAttribute( positionAttribute, i + 1 );
          pC.fromBufferAttribute( positionAttribute, i + 2 );

          cb.subVectors( pC, pB );
          ab.subVectors( pA, pB );
          cb.cross( ab );

          normalAttribute.setXYZ( i + 0, cb.x, cb.y, cb.z );
          normalAttribute.setXYZ( i + 1, cb.x, cb.y, cb.z );
          normalAttribute.setXYZ( i + 2, cb.x, cb.y, cb.z );

        }

      }

      this.normalizeNormals();

      normalAttribute.needsUpdate = true;

    }

  }

  normalizeNormals(): void {

    const normals = this.attributes.normal as VertexAttribute;

    for ( let i = 0, il = normals.count; i < il; i ++ ) {

      _vector.fromBufferAttribute( normals, i );

      _vector.normalize();

      normals.setXYZ( i, _vector.x, _vector.y, _vector.z );

    }

  }

  toNonIndexed(): BufferGeometry {

    function convertBufferAttribute( attribute: VertexAttribute, indices: TypedArray ) {

      const array = attribute.array;
      const itemSize = attribute.itemSize;
      const normalized = attribute.normalized;

      const array2 = new ( array.constructor as new ( length: number ) => TypedArray )( indices.length * itemSize );

      let index = 0, index2 = 0;

      for ( let i = 0, l = indices.length; i < l; i ++ ) {

        if ( ( attribute as InterleavedBufferAttribute ).isInterleavedBufferAttribute ) {

          index = indices[ i ]! * ( attribute as InterleavedBufferAttribute ).data.stride + ( attribute as InterleavedBufferAttribute ).offset;

        } else {

          index = indices[ i ]! * itemSize;

        }

        for ( let j = 0; j < itemSize; j ++ ) {

          array2[ index2 ++ ] = array[ index ++ ]!;

        }

      }

      return new BufferAttribute( array2, itemSize, normalized );

    }

    //

    if ( this.index === null ) {

      warn( 'BufferGeometry.toNonIndexed(): BufferGeometry is already non-indexed.' );
      return this as unknown as BufferGeometry;

    }

    const geometry2 = new BufferGeometry();

    const indices = this.index.array;
    const attributes = this.attributes as unknown as Record<string, VertexAttribute>;

    // attributes

    for ( const name in attributes ) {

      const attribute = attributes[ name ]!;

      const newAttribute = convertBufferAttribute( attribute, indices );

      geometry2.setAttribute( name, newAttribute );

    }

    // morph attributes

    const morphAttributes = this.morphAttributes;

    for ( const name in morphAttributes ) {

      const morphArray = [];
      const morphAttribute = morphAttributes[ name ]!; // morphAttribute: array of Float32BufferAttributes

      for ( let i = 0, il = morphAttribute.length; i < il; i ++ ) {

        const attribute = morphAttribute[ i ]!;

        const newAttribute = convertBufferAttribute( attribute, indices );

        morphArray.push( newAttribute );

      }

      geometry2.morphAttributes[ name ] = morphArray;

    }

    geometry2.morphTargetsRelative = this.morphTargetsRelative;

    // groups

    const groups = this.groups;

    for ( let i = 0, l = groups.length; i < l; i ++ ) {

      const group = groups[ i ]!;
      geometry2.addGroup( group.start, group.count, group.materialIndex );

    }

    return geometry2;

  }

  toJSON(): BufferGeometryJSON {

    const data: BufferGeometryJSON = {
      metadata: {
        version: 4.7,
        type: 'BufferGeometry',
        generator: 'BufferGeometry.toJSON'
      }
    } as BufferGeometryJSON;

    // standard BufferGeometry serialization

    data.uuid = this.uuid;
    data.type = ( this.parameters !== undefined && this._transformed === true ) ? 'BufferGeometry' : this.type;
    data.name = this.name;
    if ( Object.keys( this.userData ).length > 0 ) data.userData = this.userData;

    if ( this.parameters !== undefined && this._transformed !== true ) {

      const parameters = this.parameters;

      for ( const key in parameters ) {

        // the built-in geometries' constructor parameters go next to `uuid` and `type`
        if ( parameters[ key ] !== undefined ) ( data as unknown as Record<string, unknown> )[ key ] = parameters[ key ];

      }

      return data;

    }

    // for simplicity the code assumes attributes are not shared across geometries, see #15811

    const body = { attributes: {} } as NonNullable<BufferGeometryJSON[ 'data' ]>;
    data.data = body;

    const index = this.index;

    if ( index !== null ) {

      body.index = {
        type: index.array.constructor.name,
        array: Array.prototype.slice.call( index.array )
      };

    }

    const attributes = this.attributes as unknown as Record<string, { toJSON( data: object ): BufferAttributeJSON }>;

    for ( const key in attributes ) {

      const attribute = attributes[ key ]!;

      body.attributes[ key ] = attribute.toJSON( body );

    }

    const morphAttributes: Record<string, BufferAttributeJSON[]> = {};
    let hasMorphAttributes = false;

    for ( const key in this.morphAttributes ) {

      const attributeArray = this.morphAttributes[ key ]! as unknown as { toJSON( data: object ): BufferAttributeJSON }[];

      const array = [];

      for ( let i = 0, il = attributeArray.length; i < il; i ++ ) {

        const attribute = attributeArray[ i ]!;

        array.push( attribute.toJSON( body ) );

      }

      if ( array.length > 0 ) {

        morphAttributes[ key ] = array;

        hasMorphAttributes = true;

      }

    }

    if ( hasMorphAttributes ) {

      body.morphAttributes = morphAttributes;
      body.morphTargetsRelative = this.morphTargetsRelative;

    }

    const groups = this.groups;

    if ( groups.length > 0 ) {

      body.groups = JSON.parse( JSON.stringify( groups ) );

    }

    const boundingSphere = this.boundingSphere;

    if ( boundingSphere !== null ) {

      body.boundingSphere = boundingSphere.toJSON() as { center: [ number, number, number ]; radius: number };

    }

    return data;

  }

  clone(): this {

    return new ( this.constructor as new () => this )().copy( this );

  }

  copy( source: BufferGeometry<any> ): this {

    // reset

    this.index = null;
    this.attributes = {} as Attributes;
    this.morphAttributes = {};
    this.groups = [];
    this.boundingBox = null;
    this.boundingSphere = null;

    // used for storing cloned, shared data

    const data = {};

    // name

    this.name = source.name;

    // index

    const index = source.index;

    if ( index !== null ) {

      this.setIndex( index.clone() );

    }

    // attributes

    const attributes = source.attributes as Record<string, { clone( data: object ): unknown }>;

    for ( const name in attributes ) {

      const attribute = attributes[ name ]!;
      this.setAttribute( name, attribute.clone( data ) as Attributes[ string ] );

    }

    // morph attributes

    const morphAttributes = source.morphAttributes;

    for ( const name in morphAttributes ) {

      const array = [];
      const morphAttribute = morphAttributes[ name ]! as unknown as { clone( data: object ): VertexAttribute }[]; // morphAttribute: array of Float32BufferAttributes

      for ( let i = 0, l = morphAttribute.length; i < l; i ++ ) {

        array.push( morphAttribute[ i ]!.clone( data ) );

      }

      this.morphAttributes[ name ] = array;

    }

    this.morphTargetsRelative = source.morphTargetsRelative;

    // groups

    const groups = source.groups;

    for ( let i = 0, l = groups.length; i < l; i ++ ) {

      const group = groups[ i ]!;
      this.addGroup( group.start, group.count, group.materialIndex );

    }

    // bounding box

    const boundingBox = source.boundingBox;

    if ( boundingBox !== null ) {

      this.boundingBox = boundingBox.clone();

    }

    // bounding sphere

    const boundingSphere = source.boundingSphere;

    if ( boundingSphere !== null ) {

      this.boundingSphere = boundingSphere.clone();

    }

    // draw range

    this.drawRange.start = source.drawRange.start;
    this.drawRange.count = source.drawRange.count;

    // user data

    this.userData = source.userData;

    // transformed flag

    this._transformed = source._transformed;

    return this;

  }

  dispose(): void {

    this.dispatchEvent( { type: 'dispose' } as never );

  }

}
