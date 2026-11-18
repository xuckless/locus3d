// Casts a ray into a scene and collects the intersections of the objects' raycast methods; behaviour-identical to three.js Raycaster.
// Translated from three.js r187 src/core/Raycaster.js

import { Matrix4 } from '../math/Matrix4.ts';
import { Ray } from '../math/Ray.ts';
import type { Vector2 } from '../math/Vector2.ts';
import type { Vector3 } from '../math/Vector3.ts';
import type { Camera } from '../cameras/Camera.ts';
import { Layers } from './Layers.ts';
import type { Object3D } from './Object3D.ts';
import { error } from '../utils.ts';

/** A triangle of an intersected mesh. */
export interface Face {
  a: number;
  b: number;
  c: number;
  normal: Vector3;
  materialIndex: number;
}

/** One hit of a raycast; which optional fields are set depends on the intersected object's class. */
export interface Intersection<TIntersected extends Object3D = Object3D> {
  distance: number;
  distanceToRay?: number | undefined;
  point: Vector3;
  index?: number | undefined;
  face?: Face | null | undefined;
  faceIndex?: number | null | undefined;
  barycoord?: Vector3 | null;
  object: TIntersected;
  uv?: Vector2 | undefined;
  uv1?: Vector2 | undefined;
  normal?: Vector3;
  instanceId?: number | undefined;
  pointOnLine?: Vector3;
  batchId?: number;
}

export interface RaycasterParameters {
  Mesh: any; // eslint-disable-line @typescript-eslint/no-explicit-any -- as in @types/three
  Line: { threshold: number };
  Line2?: { threshold: number };
  LOD: any; // eslint-disable-line @typescript-eslint/no-explicit-any
  Points: { threshold: number };
  Sprite: any; // eslint-disable-line @typescript-eslint/no-explicit-any
}

/** What setFromXRController reads from a WebXR controller (out of scope: an XRTargetRaySpace). */
export interface XRControllerLike {
  matrixWorld: Matrix4;
}

const _matrix = /*@__PURE__*/ new Matrix4();

/** Assists with raycasting (mouse picking: working out what objects in the 3d space the mouse is over) amongst other things. */
export class Raycaster {

  declare ray: Ray;
  declare near: number;
  declare far: number;
  /** The camera for view-dependent objects such as sprites; null until set (typed non-null like @types/three). */
  declare camera: Camera;
  declare layers: Layers;
  declare params: RaycasterParameters;

  constructor( origin?: Vector3, direction?: Vector3, near = 0, far = Infinity ) {

    this.ray = new Ray( origin, direction );

    this.near = near;

    this.far = far;

    this.camera = null as unknown as Camera;

    this.layers = new Layers();

    this.params = {
      Mesh: {},
      Line: { threshold: 1 },
      LOD: {},
      Points: { threshold: 1 },
      Sprite: {}
    };

  }

  set( origin: Vector3, direction: Vector3 ): void {

    // direction is assumed to be normalized (for accurate distance calculations)

    this.ray.set( origin, direction );

  }

  setFromCamera( coords: Vector2, camera: Camera ): void {

    if ( ( camera as { isPerspectiveCamera?: boolean } ).isPerspectiveCamera ) {

      this.ray.origin.setFromMatrixPosition( camera.matrixWorld );
      this.ray.direction.set( coords.x, coords.y, 0.5 ).unproject( camera ).sub( this.ray.origin ).normalize();
      this.camera = camera;

    } else if ( ( camera as { isOrthographicCamera?: boolean } ).isOrthographicCamera ) {

      this.ray.origin.set( coords.x, coords.y, camera.projectionMatrix.elements[ 14 ]! ).unproject( camera ); // set origin in plane of camera
      this.ray.direction.set( 0, 0, - 1 ).transformDirection( camera.matrixWorld );
      this.camera = camera;

    } else {

      error( 'Raycaster: Unsupported camera type: ' + camera.type );

    }

  }

  setFromXRController( controller: XRControllerLike ): this {

    _matrix.identity().extractRotation( controller.matrixWorld );

    this.ray.origin.setFromMatrixPosition( controller.matrixWorld );
    this.ray.direction.set( 0, 0, - 1 ).applyMatrix4( _matrix );

    return this;

  }

  /** Intersections of the ray with the object (and its descendants when recursive), closest first. */
  intersectObject<TIntersected extends Object3D>( object: Object3D, recursive = true, intersects: Array<Intersection<TIntersected>> = [] ): Array<Intersection<TIntersected>> {

    intersect( object, this, intersects, recursive );

    intersects.sort( ascSort );

    return intersects;

  }

  /** Intersections of the ray with the objects (and their descendants when recursive), closest first. */
  intersectObjects<TIntersected extends Object3D>( objects: Object3D[], recursive = true, intersects: Array<Intersection<TIntersected>> = [] ): Array<Intersection<TIntersected>> {

    for ( let i = 0, l = objects.length; i < l; i ++ ) {

      intersect( objects[ i ]!, this, intersects, recursive );

    }

    intersects.sort( ascSort );

    return intersects;

  }

}

function ascSort( a: Intersection, b: Intersection ): number {

  return a.distance - b.distance;

}

function intersect( object: Object3D, raycaster: Raycaster, intersects: Intersection[], recursive: boolean ): void {

  let propagate = true;

  if ( object.layers.test( raycaster.layers ) ) {

    const result = ( object.raycast as ( raycaster: Raycaster, intersects: Intersection[] ) => unknown ).call( object, raycaster, intersects );

    if ( result === false ) propagate = false;

  }

  if ( propagate === true && recursive === true ) {

    const children = object.children;

    for ( let i = 0, l = children.length; i < l; i ++ ) {

      intersect( children[ i ]!, raycaster, intersects, true );

    }

  }

}
