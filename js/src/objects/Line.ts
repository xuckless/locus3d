// A continuous line of connected vertices; behaviour-identical to three.js Line, including its raycast.
// Translated from three.js r187 src/objects/Line.js

import { Sphere } from '../math/Sphere.ts';
import { Ray } from '../math/Ray.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Object3D } from '../core/Object3D.ts';
import type { Object3DEventMap } from '../core/Object3D.ts';
import { Vector3 } from '../math/Vector3.ts';
import type { Frustum } from '../math/Frustum.ts';
import type { FrustumArray } from '../math/FrustumArray.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import type { Material } from '../materials/Material.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import type { Intersection, Raycaster } from '../core/Raycaster.ts';
import { warn } from '../utils.ts';
import type { MorphTargetDictionary } from './ObjectsInterfaces.ts';

const _vStart = /*@__PURE__*/ new Vector3();
const _vEnd = /*@__PURE__*/ new Vector3();

const _inverseMatrix = /*@__PURE__*/ new Matrix4();
const _ray = /*@__PURE__*/ new Ray();
const _sphere = /*@__PURE__*/ new Sphere();

const _intersectPointOnRay = /*@__PURE__*/ new Vector3();
const _intersectPointOnSegment = /*@__PURE__*/ new Vector3();

export class Line<
  TGeometry extends BufferGeometry = BufferGeometry,
  TMaterial extends Material | Material[] = Material | Material[],
  TEventMap extends Object3DEventMap = Object3DEventMap,
> extends Object3D<TEventMap> {

  declare readonly isLine: true;
  declare geometry: TGeometry;
  declare material: TMaterial;
  declare morphTargetInfluences?: number[] | undefined;
  declare morphTargetDictionary?: MorphTargetDictionary | undefined;

  constructor( geometry: TGeometry = new BufferGeometry() as TGeometry, material: TMaterial = new LineBasicMaterial() as unknown as TMaterial ) {

    super();

    this.isLine = true;

    this.type = 'Line';

    this.geometry = geometry;

    this.material = material;

    this.morphTargetDictionary = undefined;

    this.morphTargetInfluences = undefined;

    this.updateMorphTargets();

  }

  override copy( source: Line<TGeometry, TMaterial, TEventMap>, recursive?: boolean ): this {

    super.copy( source, recursive );

    if ( source.morphTargetInfluences !== undefined ) {

      this.morphTargetInfluences = source.morphTargetInfluences.slice();

    } else {

      this.morphTargetInfluences = undefined;

    }

    if ( source.morphTargetDictionary !== undefined ) {

      this.morphTargetDictionary = Object.assign( {}, source.morphTargetDictionary );

    } else {

      this.morphTargetDictionary = undefined;

    }

    this.material = ( Array.isArray( source.material ) ? source.material.slice() : source.material ) as TMaterial;
    this.geometry = source.geometry;

    return this;

  }

  /** Fills the `lineDistance` attribute with the distance travelled along the line at each vertex (non-indexed geometry only). */
  computeLineDistances(): this {

    const geometry = this.geometry;

    // we assume non-indexed geometry

    if ( geometry.index === null ) {

      const positionAttribute = geometry.attributes.position!;
      const lineDistances = [ 0 ];

      for ( let i = 1, l = positionAttribute.count; i < l; i ++ ) {

        _vStart.fromBufferAttribute( positionAttribute, i - 1 );
        _vEnd.fromBufferAttribute( positionAttribute, i );

        lineDistances[ i ] = lineDistances[ i - 1 ]!;
        lineDistances[ i ] = lineDistances[ i ]! + _vStart.distanceTo( _vEnd );

      }

      geometry.setAttribute( 'lineDistance', new Float32BufferAttribute( lineDistances, 1 ) );

    } else {

      warn( 'Line.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.' );

    }

    return this;

  }

  override intersectsFrustum( frustum: Frustum | FrustumArray ): boolean {

    return frustum.intersectsObject( this as never );

  }

  override raycast( raycaster: Raycaster, intersects: Intersection[] ): void {

    const geometry = this.geometry;
    const matrixWorld = this.matrixWorld;
    const threshold = raycaster.params.Line.threshold;
    const drawRange = geometry.drawRange;

    // Checking boundingSphere distance to ray

    if ( geometry.boundingSphere === null ) geometry.computeBoundingSphere();

    _sphere.copy( geometry.boundingSphere! );
    _sphere.applyMatrix4( matrixWorld );
    _sphere.radius += threshold;

    if ( raycaster.ray.intersectsSphere( _sphere ) === false ) return;

    //

    _inverseMatrix.copy( matrixWorld ).invert();
    _ray.copy( raycaster.ray ).applyMatrix4( _inverseMatrix );

    const localThreshold = threshold / ( ( this.scale.x + this.scale.y + this.scale.z ) / 3 );
    const localThresholdSq = localThreshold * localThreshold;

    const step = ( this as { isLineSegments?: boolean } ).isLineSegments ? 2 : 1;

    const index = geometry.index;
    const attributes = geometry.attributes;
    const positionAttribute = attributes.position!;

    if ( index !== null ) {

      const start = Math.max( 0, drawRange.start );
      const end = Math.min( index.count, ( drawRange.start + drawRange.count ) );

      for ( let i = start, l = end - 1; i < l; i += step ) {

        const a = index.getX( i );
        const b = index.getX( i + 1 );

        const intersect = checkIntersection( this, raycaster, _ray, localThresholdSq, a, b, i );

        if ( intersect ) {

          intersects.push( intersect );

        }

      }

      if ( ( this as { isLineLoop?: boolean } ).isLineLoop ) {

        const a = index.getX( end - 1 );
        const b = index.getX( start );

        const intersect = checkIntersection( this, raycaster, _ray, localThresholdSq, a, b, end - 1 );

        if ( intersect ) {

          intersects.push( intersect );

        }

      }

    } else {

      const start = Math.max( 0, drawRange.start );
      const end = Math.min( positionAttribute.count, ( drawRange.start + drawRange.count ) );

      for ( let i = start, l = end - 1; i < l; i += step ) {

        const intersect = checkIntersection( this, raycaster, _ray, localThresholdSq, i, i + 1, i );

        if ( intersect ) {

          intersects.push( intersect );

        }

      }

      if ( ( this as { isLineLoop?: boolean } ).isLineLoop ) {

        const intersect = checkIntersection( this, raycaster, _ray, localThresholdSq, end - 1, start, end - 1 );

        if ( intersect ) {

          intersects.push( intersect );

        }

      }

    }

  }

  /** Rebuilds `morphTargetInfluences` and `morphTargetDictionary` from the geometry's first morph attribute set. */
  updateMorphTargets(): void {

    const geometry = this.geometry;

    const morphAttributes = geometry.morphAttributes;
    const keys = Object.keys( morphAttributes );

    if ( keys.length > 0 ) {

      const morphAttribute = morphAttributes[ keys[ 0 ]! ];

      if ( morphAttribute !== undefined ) {

        this.morphTargetInfluences = [];
        this.morphTargetDictionary = {};

        for ( let m = 0, ml = morphAttribute.length; m < ml; m ++ ) {

          const name = morphAttribute[ m ]!.name || String( m );

          this.morphTargetInfluences.push( 0 );
          this.morphTargetDictionary[ name ] = m;

        }

      }

    }

  }

}

function checkIntersection( object: Line, raycaster: Raycaster, ray: Ray, thresholdSq: number, a: number, b: number, i: number ): Intersection | undefined {

  const positionAttribute = object.geometry.attributes.position!;

  _vStart.fromBufferAttribute( positionAttribute, a );
  _vEnd.fromBufferAttribute( positionAttribute, b );

  const distSq = ray.distanceSqToSegment( _vStart, _vEnd, _intersectPointOnRay, _intersectPointOnSegment );

  if ( distSq > thresholdSq ) return;

  _intersectPointOnRay.applyMatrix4( object.matrixWorld ); // Move back to world space for distance calculation

  const distance = raycaster.ray.origin.distanceTo( _intersectPointOnRay );

  if ( distance < raycaster.near || distance > raycaster.far ) return;

  return {

    distance: distance,
    // What do we want? intersection point on the ray or on the segment??
    // point: raycaster.ray.at( distance ),
    point: _intersectPointOnSegment.clone().applyMatrix4( object.matrixWorld ),
    index: i,
    face: null,
    faceIndex: null,
    barycoord: null,
    object: object

  };

}
