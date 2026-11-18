// Camera with orthographic projection; behaviour-identical to three.js OrthographicCamera.
// Translated from three.js r187 src/cameras/OrthographicCamera.js

import type { Object3DEventMap, Object3DJSON, Object3DJSONObject, JSONMeta } from '../core/Object3D.ts';
import { Camera } from './Camera.ts';
import type { CameraViewOffset } from './CamerasInterfaces.ts';

export interface OrthographicCameraJSONObject extends Object3DJSONObject {
  zoom: number;
  left: number;
  right: number;
  top: number;
  bottom: number;
  near: number;
  far: number;
  view?: CameraViewOffset;
}

export interface OrthographicCameraJSON extends Object3DJSON {
  object: OrthographicCameraJSONObject;
}

export class OrthographicCamera<TEventMap extends Object3DEventMap = Object3DEventMap> extends Camera<TEventMap> {

  declare readonly isOrthographicCamera: true;
  declare zoom: number;
  declare view: CameraViewOffset | null;
  declare left: number;
  declare right: number;
  declare top: number;
  declare bottom: number;
  declare near: number;
  declare far: number;

  constructor( left = - 1, right = 1, top = 1, bottom = - 1, near = 0.1, far = 2000 ) {

    super();

    this.isOrthographicCamera = true;

    this.type = 'OrthographicCamera';

    this.zoom = 1;
    this.view = null;

    this.left = left;
    this.right = right;
    this.top = top;
    this.bottom = bottom;

    this.near = near;
    this.far = far;

    this.updateProjectionMatrix();

  }

  override copy( source: OrthographicCamera, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.left = source.left;
    this.right = source.right;
    this.top = source.top;
    this.bottom = source.bottom;
    this.near = source.near;
    this.far = source.far;

    this.zoom = source.zoom;
    this.view = source.view === null ? null : Object.assign( {}, source.view );

    return this;

  }

  /** Sets an offset in a larger frustum, for multi-window or multi-monitor setups (see PerspectiveCamera.setViewOffset). */
  setViewOffset( fullWidth: number, fullHeight: number, x: number, y: number, width: number, height: number ): void {

    if ( this.view === null ) {

      this.view = {
        enabled: true,
        fullWidth: 1,
        fullHeight: 1,
        offsetX: 0,
        offsetY: 0,
        width: 1,
        height: 1
      };

    }

    this.view.enabled = true;
    this.view.fullWidth = fullWidth;
    this.view.fullHeight = fullHeight;
    this.view.offsetX = x;
    this.view.offsetY = y;
    this.view.width = width;
    this.view.height = height;

    this.updateProjectionMatrix();

  }

  clearViewOffset(): void {

    if ( this.view !== null ) {

      this.view.enabled = false;

    }

    this.updateProjectionMatrix();

  }

  /** Must be called after any change of camera properties. */
  updateProjectionMatrix(): void {

    const dx = ( this.right - this.left ) / ( 2 * this.zoom );
    const dy = ( this.top - this.bottom ) / ( 2 * this.zoom );
    const cx = ( this.right + this.left ) / 2;
    const cy = ( this.top + this.bottom ) / 2;

    let left = cx - dx;
    let right = cx + dx;
    let top = cy + dy;
    let bottom = cy - dy;

    if ( this.view !== null && this.view.enabled ) {

      const scaleW = ( this.right - this.left ) / this.view.fullWidth / this.zoom;
      const scaleH = ( this.top - this.bottom ) / this.view.fullHeight / this.zoom;

      left += scaleW * this.view.offsetX;
      right = left + scaleW * this.view.width;
      top -= scaleH * this.view.offsetY;
      bottom = top - scaleH * this.view.height;

    }

    this.projectionMatrix.makeOrthographic( left, right, top, bottom, this.near, this.far, this.coordinateSystem, this.reversedDepth );

    this.projectionMatrixInverse.copy( this.projectionMatrix ).invert();

  }

  override toJSON( meta?: JSONMeta | string ): OrthographicCameraJSON {

    const data = super.toJSON( meta ) as OrthographicCameraJSON;

    data.object.zoom = this.zoom;
    data.object.left = this.left;
    data.object.right = this.right;
    data.object.top = this.top;
    data.object.bottom = this.bottom;
    data.object.near = this.near;
    data.object.far = this.far;

    if ( this.view !== null ) data.object.view = Object.assign( {}, this.view );

    return data;

  }

}
