// A class for displaying points or point clouds; behaviour-identical to three.js Points, including its raycast.
// Translated from three.js r187 src/objects/Points.js

import { Sphere } from '../math/Sphere.ts';
import { Ray } from '../math/Ray.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Object3D } from '../core/Object3D.ts';
import type { Object3DEventMap } from '../core/Object3D.ts';
import { Vector3 } from '../math/Vector3.ts';
import type { Frustum } from '../math/Frustum.ts';
import type { FrustumArray } from '../math/FrustumArray.ts';
import { PointsMaterial } from '../materials/PointsMaterial.ts';
import type { Material } from '../materials/Material.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import type { NormalOrGLBufferAttributes } from '../core/BufferGeometry.ts';
import type { Intersection, Raycaster } from '../core/Raycaster.ts';
import type { BufferAttributeLike } from '../math/MathInterfaces.ts';
import type { MorphTargetDictionary } from './ObjectsInterfaces.ts';

const _inverseMatrix = /*@__PURE__*/ new Matrix4();
const _ray = /*@__PURE__*/ new Ray();
const _sphere = /*@__PURE__*/ new Sphere();
const _position = /*@__PURE__*/ new Vector3();

export class Points<
  TGeometry extends BufferGeometry<NormalOrGLBufferAttributes> = BufferGeometry,
  TMaterial extends Material | Material[] = Material | Material[],
  TEventMap extends Object3DEventMap = Object3DEventMap,
> extends Object3D<TEventMap> {

  declare readonly isPoints: true;
  declare morphTargetInfluences?: number[] | undefined;
  declare morphTargetDictionary?: MorphTargetDictionary | undefined;
  declare geometry: TGeometry;
  declare material: TMaterial;

  constructor( geometry: TGeometry = new BufferGeometry() as unknown as TGeometry, material: TMaterial = new PointsMaterial() as unknown as TMaterial ) {

    super();

    this.isPoints = true;

    this.type = 'Points';

    this.geometry = geometry;

    this.material = material;

    this.morphTargetDictionary = undefined;

    this.morphTargetInfluences = undefined;

    this.updateMorphTargets();

  }

  override copy( source: Points<TGeometry, TMaterial, TEventMap>, recursive?: boolean ): this {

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

  override intersectsFrustum( frustum: Frustum | FrustumArray ): boolean {

    return frustum.intersectsObject( this as never );

  }

  override raycast( raycaster: Raycaster, intersects: Intersection[] ): void {

    const geometry = this.geometry;
    const matrixWorld = this.matrixWorld;
    const threshold = raycaster.params.Points.threshold;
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

    const index = geometry.index;
    const attributes = geometry.attributes;
    const positionAttribute = attributes.position as unknown as BufferAttributeLike & { count: number };

    if ( index !== null ) {

      const start = Math.max( 0, drawRange.start );
      const end = Math.min( index.count, ( drawRange.start + drawRange.count ) );

      for ( let i = start, il = end; i < il; i ++ ) {

        const a = index.getX( i );

        _position.fromBufferAttribute( positionAttribute, a );

        testPoint( _position, a, localThresholdSq, matrixWorld, raycaster, intersects, this );

      }

    } else {

      const start = Math.max( 0, drawRange.start );
      const end = Math.min( positionAttribute.count, ( drawRange.start + drawRange.count ) );

      for ( let i = start, l = end; i < l; i ++ ) {

        _position.fromBufferAttribute( positionAttribute, i );

        testPoint( _position, i, localThresholdSq, matrixWorld, raycaster, intersects, this );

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

function testPoint( point: Vector3, index: number, localThresholdSq: number, matrixWorld: Matrix4, raycaster: Raycaster, intersects: Intersection[], object: Points<BufferGeometry<NormalOrGLBufferAttributes>> ): void {

  const rayPointDistanceSq = _ray.distanceSqToPoint( point );

  if ( rayPointDistanceSq < localThresholdSq ) {

    const intersectPoint = new Vector3();

    _ray.closestPointToPoint( point, intersectPoint );
    intersectPoint.applyMatrix4( matrixWorld );

    const distance = raycaster.ray.origin.distanceTo( intersectPoint );

    if ( distance < raycaster.near || distance > raycaster.far ) return;

    intersects.push( {

      distance: distance,
      distanceToRay: Math.sqrt( rayPointDistanceSq ),
      point: intersectPoint,
      index: index,
      face: null,
      faceIndex: null,
      barycoord: null,
      object: object

    } );

  }

}
