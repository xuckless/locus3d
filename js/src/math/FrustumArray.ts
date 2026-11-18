// Union of several frusta (one per camera of an ArrayCamera); behaviour-identical to three.js FrustumArray.
// Translated from three.js r187 src/math/FrustumArray.js

import { WebGLCoordinateSystem } from '../constants.ts';
import { Frustum } from './Frustum.ts';
import { Matrix4 } from './Matrix4.ts';
import type { CoordinateSystem } from '../constants.ts';
import type { Box3 } from './Box3.ts';
import type { Sphere } from './Sphere.ts';
import type { Vector3 } from './Vector3.ts';
import type { ArrayCameraLike, BoundingSphereObjectLike, SpriteLike } from './MathInterfaces.ts';

const _projScreenMatrix = /*@__PURE__*/ new Matrix4();

// Merged declaration: the fields are typed here (not as class fields) so the constructor controls own-key order.
export interface FrustumArray {
  coordinateSystem: CoordinateSystem;
  _frustums: Frustum[];
  _count: number;
}

export class FrustumArray {

  constructor() {

    this.coordinateSystem = WebGLCoordinateSystem;

    this._frustums = [];

    this._count = 0;

  }

  setFromArrayCamera( cameraArray: ArrayCameraLike ) {

    const cameras = cameraArray.cameras;
    const frustums = this._frustums;

    for ( let i = 0; i < cameras.length; i ++ ) {

      const camera = cameras[ i ]!;

      _projScreenMatrix.multiplyMatrices( camera.projectionMatrix, camera.matrixWorldInverse );

      if ( frustums[ i ] === undefined ) frustums[ i ] = new Frustum();

      frustums[ i ]!.setFromProjectionMatrix( _projScreenMatrix, camera.coordinateSystem, camera.reversedDepth );

    }

    this._count = cameras.length;

    return this;

  }

  getFrustum( index: number ): Frustum | undefined {

    return this._frustums[ index ];

  }

  intersectsObject( object: BoundingSphereObjectLike ) {

    const frustums = this._frustums;

    for ( let i = 0; i < this._count; i ++ ) {

      if ( frustums[ i ]!.intersectsObject( object ) ) return true;

    }

    return false;

  }

  intersectsSprite( sprite: SpriteLike ) {

    const frustums = this._frustums;

    for ( let i = 0; i < this._count; i ++ ) {

      if ( frustums[ i ]!.intersectsSprite( sprite ) ) return true;

    }

    return false;

  }

  intersectsSphere( sphere: Sphere ) {

    const frustums = this._frustums;

    for ( let i = 0; i < this._count; i ++ ) {

      if ( frustums[ i ]!.intersectsSphere( sphere ) ) return true;

    }

    return false;

  }

  intersectsBox( box: Box3 ) {

    const frustums = this._frustums;

    for ( let i = 0; i < this._count; i ++ ) {

      if ( frustums[ i ]!.intersectsBox( box ) ) return true;

    }

    return false;

  }

  containsPoint( point: Vector3 ) {

    const frustums = this._frustums;

    for ( let i = 0; i < this._count; i ++ ) {

      if ( frustums[ i ]!.containsPoint( point ) ) return true;

    }

    return false;

  }

  copy( source: FrustumArray ) {

    this.coordinateSystem = source.coordinateSystem;

    const frustums = this._frustums;
    const sourceFrustums = source._frustums;

    for ( let i = 0; i < source._count; i ++ ) {

      if ( frustums[ i ] === undefined ) frustums[ i ] = new Frustum();

      frustums[ i ]!.copy( sourceFrustums[ i ]! );

    }

    this._count = source._count;

    return this;

  }

  clone() {

    return new FrustumArray().copy( this );

  }

}
