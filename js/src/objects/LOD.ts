// Level of detail: shows one of several child objects depending on the distance to the camera; behaviour-identical to three.js LOD.
// Translated from three.js r187 src/objects/LOD.js

import { Vector3 } from '../math/Vector3.ts';
import { Object3D } from '../core/Object3D.ts';
import type { JSONMeta, Object3DEventMap, Object3DJSON, Object3DJSONObject } from '../core/Object3D.ts';
import type { Camera } from '../cameras/Camera.ts';
import type { Intersection, Raycaster } from '../core/Raycaster.ts';

const _v1 = /*@__PURE__*/ new Vector3();
const _v2 = /*@__PURE__*/ new Vector3();

export interface LODJSONObject extends Object3DJSONObject {
  autoUpdate?: boolean;
  levels: Array<{ object: string; distance: number; hysteresis: number }>;
}

export interface LODJSON extends Object3DJSON {
  object: LODJSONObject;
}

export class LOD<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {

  declare readonly isLOD: true;
  declare _currentLevel: number;
  declare readonly levels: Array<{ object: Object3D; distance: number; hysteresis: number }>;
  declare autoUpdate: boolean;

  constructor() {

    super();

    this.isLOD = true;

    this._currentLevel = 0;

    this.type = 'LOD';

    Object.defineProperties( this, {
      levels: {
        enumerable: true,
        value: []
      }
    } );

    this.autoUpdate = true;

  }

  override copy( source: LOD ): this {

    super.copy( source, false );

    const levels = source.levels;

    for ( let i = 0, l = levels.length; i < l; i ++ ) {

      const level = levels[ i ]!;

      this.addLevel( level.object.clone(), level.distance, level.hysteresis );

    }

    this.autoUpdate = source.autoUpdate;

    return this;

  }

  addLevel( object: Object3D, distance = 0, hysteresis = 0 ): this {

    distance = Math.abs( distance );

    const levels = this.levels;

    let l;

    for ( l = 0; l < levels.length; l ++ ) {

      if ( distance < levels[ l ]!.distance ) {

        break;

      }

    }

    levels.splice( l, 0, { distance: distance, hysteresis: hysteresis, object: object } );

    this.add( object );

    return this;

  }

  removeLevel( distance: number ): boolean {

    const levels = this.levels;

    for ( let i = 0; i < levels.length; i ++ ) {

      if ( levels[ i ]!.distance === distance ) {

        const removedElements = levels.splice( i, 1 );
        this.remove( removedElements[ 0 ]!.object );

        return true;

      }

    }

    return false;

  }

  getCurrentLevel(): number {

    return this._currentLevel;

  }

  getObjectForDistance( distance: number ): Object3D | null {

    const levels = this.levels;

    if ( levels.length > 0 ) {

      let i, l;

      for ( i = 1, l = levels.length; i < l; i ++ ) {

        let levelDistance = levels[ i ]!.distance;

        if ( levels[ i ]!.object.visible ) {

          levelDistance -= levelDistance * levels[ i ]!.hysteresis;

        }

        if ( distance < levelDistance ) {

          break;

        }

      }

      return levels[ i - 1 ]!.object;

    }

    return null;

  }

  override raycast( raycaster: Raycaster, intersects: Intersection[] ): void {

    const levels = this.levels;

    if ( levels.length > 0 ) {

      _v1.setFromMatrixPosition( this.matrixWorld );

      const distance = raycaster.ray.origin.distanceTo( _v1 );

      this.getObjectForDistance( distance )!.raycast( raycaster, intersects );

    }

  }

  update( camera: Camera ): void {

    const levels = this.levels;

    if ( levels.length > 1 ) {

      _v1.setFromMatrixPosition( camera.matrixWorld );
      _v2.setFromMatrixPosition( this.matrixWorld );

      const distance = _v1.distanceTo( _v2 ) / ( camera as unknown as { zoom: number } ).zoom;

      levels[ 0 ]!.object.visible = true;

      let i, l;

      for ( i = 1, l = levels.length; i < l; i ++ ) {

        let levelDistance = levels[ i ]!.distance;

        if ( levels[ i ]!.object.visible ) {

          levelDistance -= levelDistance * levels[ i ]!.hysteresis;

        }

        if ( distance >= levelDistance ) {

          levels[ i - 1 ]!.object.visible = false;
          levels[ i ]!.object.visible = true;

        } else {

          break;

        }

      }

      this._currentLevel = i - 1;

      for ( ; i < l; i ++ ) {

        levels[ i ]!.object.visible = false;

      }

    }

  }

  override toJSON( meta?: JSONMeta | string ): LODJSON {

    const data = super.toJSON( meta ) as LODJSON;

    data.object.autoUpdate = this.autoUpdate;

    data.object.levels = [];

    const levels = this.levels;

    for ( let i = 0, l = levels.length; i < l; i ++ ) {

      const level = levels[ i ]!;

      data.object.levels.push( {
        object: level.object.uuid,
        distance: level.distance,
        hysteresis: level.hysteresis
      } );

    }

    return data;

  }

}
