// A triangle mesh (geometry + one material or one per geometry group); behaviour-identical to three.js Mesh, including
// morph-target bookkeeping and raycast. Translated from three.js r187 src/objects/Mesh.js.
//
// locus3d (engine binding): the node record carries the geometry and material handles (mesh-binding.ts). So that
// changes reach the engine without a per-frame walk, `geometry`, `material`, `renderOrder`, `frustumCulled`, `layers`
// and `layers.mask` are own enumerable accessors at three's key positions (values, key order and JSON match three);
// their setters rewrite the node record. Assigning onBeforeRender/onAfterRender registers the mesh for the renderer's
// callbacks (renderers/render-callbacks.ts) through an accessor on Mesh.prototype.
import { BackSide, FrontSide } from '../constants.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { node, type NodeState } from '../core/object-state.ts';
import { Object3D, type Object3DEventMap } from '../core/Object3D.ts';
import type { Intersection, Raycaster } from '../core/Raycaster.ts';
import { RENDER_TRACKED, TRACKED_ACCESSORS } from '../core/render-tracking.ts';
import type { Material } from '../materials/Material.ts';
import { MeshBasicMaterial } from '../materials/MeshBasicMaterial.ts';
import type { Frustum } from '../math/Frustum.ts';
import type { FrustumArray } from '../math/FrustumArray.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Ray } from '../math/Ray.ts';
import { Sphere } from '../math/Sphere.ts';
import { Triangle } from '../math/Triangle.ts';
import { Vector2 } from '../math/Vector2.ts';
import { Vector3 } from '../math/Vector3.ts';
import { registerRenderCallbacks } from '../renderers/render-callbacks.ts';
import { writeMeshKindFields } from './mesh-binding.ts';
import type { MorphTargetDictionary } from './ObjectsInterfaces.ts';

const _inverseMatrix = /*@__PURE__*/ new Matrix4();
const _ray = /*@__PURE__*/ new Ray();
const _sphere = /*@__PURE__*/ new Sphere();
const _sphereHitAt = /*@__PURE__*/ new Vector3();

const _vA = /*@__PURE__*/ new Vector3();
const _vB = /*@__PURE__*/ new Vector3();
const _vC = /*@__PURE__*/ new Vector3();

const _tempA = /*@__PURE__*/ new Vector3();
const _morphA = /*@__PURE__*/ new Vector3();

const _intersectionPoint = /*@__PURE__*/ new Vector3();
const _intersectionPointWorld = /*@__PURE__*/ new Vector3();

export class Mesh<
  TGeometry extends BufferGeometry = BufferGeometry,
  TMaterial extends Material | Material[] = Material | Material[],
  TEventMap extends Object3DEventMap = Object3DEventMap,
> extends Object3D<TEventMap> {

  declare readonly isMesh: true;
  declare geometry: TGeometry;
  declare material: TMaterial;
  declare morphTargetDictionary?: MorphTargetDictionary | undefined;
  declare morphTargetInfluences?: number[] | undefined;
  declare count: number;

  constructor( geometry: TGeometry = new BufferGeometry() as TGeometry, material: TMaterial = new MeshBasicMaterial() as unknown as TMaterial ) {

    super();

    const n = node( this );
    n.kind = 'Mesh';
    n.writeKindFields = writeMeshKindFields as NodeState[ 'writeKindFields' ];

    ( this as { isMesh: boolean } ).isMesh = true;

    this.type = 'Mesh';

    // Tracked like renderOrder/frustumCulled/layers (which Object3D defined at their positions): shared accessors.
    n.geometry = geometry;
    n.material = material;
    Object.defineProperty( this, 'geometry', TRACKED_ACCESSORS.geometry );
    Object.defineProperty( this, 'material', TRACKED_ACCESSORS.material );

    this.morphTargetDictionary = undefined;
    this.morphTargetInfluences = undefined;

    this.count = 1;

    this.updateMorphTargets();

  }

  override copy( source: Mesh<TGeometry, TMaterial, TEventMap>, recursive?: boolean ): this {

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

  /** Sets up morphTargetInfluences and morphTargetDictionary from the geometry's first morph attribute. */
  updateMorphTargets(): void {

    const geometry = this.geometry;

    const morphAttributes = geometry.morphAttributes as Record<string, { name?: string }[] | undefined>;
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

  /** The position of vertex `index` in local space, with morph targets applied. */
  getVertexPosition( index: number, target: Vector3 ): Vector3 {

    const geometry = this.geometry;
    const position = geometry.attributes.position as never;
    const morphPosition = ( geometry.morphAttributes as Record<string, unknown[] | undefined> ).position;
    const morphTargetsRelative = geometry.morphTargetsRelative;

    target.fromBufferAttribute( position, index );

    const morphInfluences = this.morphTargetInfluences;

    if ( morphPosition && morphInfluences ) {

      _morphA.set( 0, 0, 0 );

      for ( let i = 0, il = morphPosition.length; i < il; i ++ ) {

        const influence = morphInfluences[ i ]!;
        const morphAttribute = morphPosition[ i ] as never;

        if ( influence === 0 ) continue;

        _tempA.fromBufferAttribute( morphAttribute, index );

        if ( morphTargetsRelative ) {

          _morphA.addScaledVector( _tempA, influence );

        } else {

          _morphA.addScaledVector( _tempA.sub( target ), influence );

        }

      }

      target.add( _morphA );

    }

    return target;

  }

  override intersectsFrustum( frustum: Frustum | FrustumArray ): boolean {

    return frustum.intersectsObject( this as never );

  }

  override raycast( raycaster: Raycaster, intersects: Intersection[] ): void {

    const geometry = this.geometry;
    const material = this.material;
    const matrixWorld = this.matrixWorld;

    if ( material === undefined ) return;

    // test with bounding sphere in world space

    if ( geometry.boundingSphere === null ) geometry.computeBoundingSphere();

    _sphere.copy( geometry.boundingSphere! );
    _sphere.applyMatrix4( matrixWorld );

    // check distance from ray origin to bounding sphere

    _ray.copy( raycaster.ray ).recast( raycaster.near );

    if ( _sphere.containsPoint( _ray.origin ) === false ) {

      if ( _ray.intersectSphere( _sphere, _sphereHitAt ) === null ) return;

      if ( _ray.origin.distanceToSquared( _sphereHitAt ) > ( raycaster.far - raycaster.near ) ** 2 ) return;

    }

    // convert ray to local space of mesh

    _inverseMatrix.copy( matrixWorld ).invert();
    _ray.copy( raycaster.ray ).applyMatrix4( _inverseMatrix );

    // test with bounding box in local space

    if ( geometry.boundingBox !== null ) {

      if ( _ray.intersectsBox( geometry.boundingBox ) === false ) return;

    }

    // test for intersections with geometry

    this._computeIntersections( raycaster, intersects, _ray );

  }

  _computeIntersections( raycaster: Raycaster, intersects: Intersection[], rayLocalSpace: Ray ): void {

    let intersection: Intersection | null;

    const geometry = this.geometry;
    const material = this.material as Material | Material[];

    const index = geometry.index;
    const attributes = geometry.attributes as Record<string, never>;
    const position = attributes.position as { count: number } | undefined;
    const uv = attributes.uv;
    const uv1 = attributes.uv1;
    const normal = attributes.normal;
    const groups = geometry.groups;
    const drawRange = geometry.drawRange;

    if ( index !== null ) {

      // indexed buffer geometry

      if ( Array.isArray( material ) ) {

        for ( let i = 0, il = groups.length; i < il; i ++ ) {

          const group = groups[ i ]!;
          const groupMaterial = material[ group.materialIndex! ]!;

          const start = Math.max( group.start, drawRange.start );
          const end = Math.min( index.count, Math.min( ( group.start + group.count ), ( drawRange.start + drawRange.count ) ) );

          for ( let j = start, jl = end; j < jl; j += 3 ) {

            const a = index.getX( j );
            const b = index.getX( j + 1 );
            const c = index.getX( j + 2 );

            intersection = checkGeometryIntersection( this, groupMaterial, raycaster, rayLocalSpace, uv, uv1, normal, a, b, c );

            if ( intersection ) {

              intersection.faceIndex = Math.floor( j / 3 ); // triangle number in indexed buffer semantics
              intersection.face!.materialIndex = group.materialIndex!;
              intersects.push( intersection );

            }

          }

        }

      } else {

        const start = Math.max( 0, drawRange.start );
        const end = Math.min( index.count, ( drawRange.start + drawRange.count ) );

        for ( let i = start, il = end; i < il; i += 3 ) {

          const a = index.getX( i );
          const b = index.getX( i + 1 );
          const c = index.getX( i + 2 );

          intersection = checkGeometryIntersection( this, material, raycaster, rayLocalSpace, uv, uv1, normal, a, b, c );

          if ( intersection ) {

            intersection.faceIndex = Math.floor( i / 3 ); // triangle number in indexed buffer semantics
            intersects.push( intersection );

          }

        }

      }

    } else if ( position !== undefined ) {

      // non-indexed buffer geometry

      if ( Array.isArray( material ) ) {

        for ( let i = 0, il = groups.length; i < il; i ++ ) {

          const group = groups[ i ]!;
          const groupMaterial = material[ group.materialIndex! ]!;

          const start = Math.max( group.start, drawRange.start );
          const end = Math.min( position.count, Math.min( ( group.start + group.count ), ( drawRange.start + drawRange.count ) ) );

          for ( let j = start, jl = end; j < jl; j += 3 ) {

            const a = j;
            const b = j + 1;
            const c = j + 2;

            intersection = checkGeometryIntersection( this, groupMaterial, raycaster, rayLocalSpace, uv, uv1, normal, a, b, c );

            if ( intersection ) {

              intersection.faceIndex = Math.floor( j / 3 ); // triangle number in non-indexed buffer semantics
              intersection.face!.materialIndex = group.materialIndex!;
              intersects.push( intersection );

            }

          }

        }

      } else {

        const start = Math.max( 0, drawRange.start );
        const end = Math.min( position.count, ( drawRange.start + drawRange.count ) );

        for ( let i = start, il = end; i < il; i += 3 ) {

          const a = i;
          const b = i + 1;
          const c = i + 2;

          intersection = checkGeometryIntersection( this, material, raycaster, rayLocalSpace, uv, uv1, normal, a, b, c );

          if ( intersection ) {

            intersection.faceIndex = Math.floor( i / 3 ); // triangle number in non-indexed buffer semantics
            intersects.push( intersection );

          }

        }

      }

    }

  }

}

// Assigning a render callback registers the mesh with the renderer, then stores the function as the own data property
// three's assignment creates. Reads before any assignment see Object3D's no-op.
Object.defineProperty( Mesh.prototype, RENDER_TRACKED, { value: true } );

for ( const key of [ 'onBeforeRender', 'onAfterRender' ] as const ) {

  Object.defineProperty( Mesh.prototype, key, {
    get: () => Object3D.prototype[ key ],
    set( this: Mesh, fn: unknown ) {

      Object.defineProperty( this, key, { value: fn, writable: true, enumerable: true, configurable: true } );
      registerRenderCallbacks( this );

    },
    enumerable: false,
    configurable: true,
  } );

}

function checkIntersection( object: Mesh, material: Material, raycaster: Raycaster, ray: Ray, pA: Vector3, pB: Vector3, pC: Vector3, point: Vector3 ): Intersection | null {

  let intersect;

  if ( material.side === BackSide ) {

    intersect = ray.intersectTriangle( pC, pB, pA, true, point );

  } else {

    intersect = ray.intersectTriangle( pA, pB, pC, ( material.side === FrontSide ), point );

  }

  if ( intersect === null ) return null;

  _intersectionPointWorld.copy( point );
  _intersectionPointWorld.applyMatrix4( object.matrixWorld );

  const distance = raycaster.ray.origin.distanceTo( _intersectionPointWorld );

  if ( distance < raycaster.near || distance > raycaster.far ) return null;

  return {
    distance: distance,
    point: _intersectionPointWorld.clone(),
    object: object
  } as Intersection;

}

function checkGeometryIntersection( object: Mesh, material: Material, raycaster: Raycaster, ray: Ray, uv: unknown, uv1: unknown, normal: unknown, a: number, b: number, c: number ): Intersection | null {

  object.getVertexPosition( a, _vA );
  object.getVertexPosition( b, _vB );
  object.getVertexPosition( c, _vC );

  const intersection = checkIntersection( object, material, raycaster, ray, _vA, _vB, _vC, _intersectionPoint );

  if ( intersection ) {

    const barycoord = new Vector3();
    Triangle.getBarycoord( _intersectionPoint, _vA, _vB, _vC, barycoord );

    if ( uv ) {

      intersection.uv = Triangle.getInterpolatedAttribute( uv as never, a, b, c, barycoord, new Vector2() );

    }

    if ( uv1 ) {

      intersection.uv1 = Triangle.getInterpolatedAttribute( uv1 as never, a, b, c, barycoord, new Vector2() );

    }

    if ( normal ) {

      intersection.normal = Triangle.getInterpolatedAttribute( normal as never, a, b, c, barycoord, new Vector3() );

      if ( intersection.normal.dot( ray.direction ) > 0 ) {

        intersection.normal.multiplyScalar( - 1 );

      }

    }

    const face = {
      a: a,
      b: b,
      c: c,
      normal: new Vector3(),
      materialIndex: 0
    };

    Triangle.getNormal( _vA, _vB, _vC, face.normal );

    intersection.face = face;
    intersection.barycoord = barycoord;

  }

  return intersection;

}
