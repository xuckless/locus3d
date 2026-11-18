// Camera with perspective projection; behaviour-identical to three.js PerspectiveCamera.
// Translated from three.js r187 src/cameras/PerspectiveCamera.js

import type { Object3DEventMap, Object3DJSON, Object3DJSONObject, JSONMeta } from '../core/Object3D.ts';
import { RAD2DEG, DEG2RAD } from '../math/MathUtils.ts';
import { Vector2 } from '../math/Vector2.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Camera } from './Camera.ts';
import type { CameraViewOffset } from './CamerasInterfaces.ts';

export interface PerspectiveCameraJSONObject extends Object3DJSONObject {
  fov: number;
  zoom: number;
  near: number;
  far: number;
  focus: number;
  aspect: number;
  view?: CameraViewOffset;
  filmGauge: number;
  filmOffset: number;
}

export interface PerspectiveCameraJSON extends Object3DJSON {
  object: PerspectiveCameraJSONObject;
}

const _v3 = /*@__PURE__*/ new Vector3();
const _minTarget = /*@__PURE__*/ new Vector2();
const _maxTarget = /*@__PURE__*/ new Vector2();

export class PerspectiveCamera<TEventMap extends Object3DEventMap = Object3DEventMap> extends Camera<TEventMap> {

  declare readonly isPerspectiveCamera: true;
  declare fov: number;
  declare zoom: number;
  declare near: number;
  declare far: number;
  declare focus: number;
  declare aspect: number;
  declare view: CameraViewOffset | null;
  declare filmGauge: number;
  declare filmOffset: number;

  constructor( fov = 50, aspect = 1, near = 0.1, far = 2000 ) {

    super();

    this.isPerspectiveCamera = true;

    this.type = 'PerspectiveCamera';

    this.fov = fov;
    this.zoom = 1;

    this.near = near;
    this.far = far;
    this.focus = 10;

    this.aspect = aspect;
    this.view = null;

    this.filmGauge = 35; // width of the film (default in millimeters)
    this.filmOffset = 0; // horizontal film offset (same unit as gauge)

    this.updateProjectionMatrix();

  }

  override copy( source: PerspectiveCamera, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.fov = source.fov;
    this.zoom = source.zoom;

    this.near = source.near;
    this.far = source.far;
    this.focus = source.focus;

    this.aspect = source.aspect;
    this.view = source.view === null ? null : Object.assign( {}, source.view );

    this.filmGauge = source.filmGauge;
    this.filmOffset = source.filmOffset;

    return this;

  }

  /**
   * Sets the FOV by focal length in respect to the current filmGauge (default 35: a 35mm full frame camera).
   * Values for focal length and film gauge must have the same unit.
   */
  setFocalLength( focalLength: number ): void {

    /** see {@link http://www.bobatkins.com/photography/technical/field_of_view.html} */
    const vExtentSlope = 0.5 * this.getFilmHeight() / focalLength;

    this.fov = RAD2DEG * 2 * Math.atan( vExtentSlope );
    this.updateProjectionMatrix();

  }

  /** The focal length from the current fov and filmGauge. */
  getFocalLength(): number {

    const vExtentSlope = Math.tan( DEG2RAD * 0.5 * this.fov );

    return 0.5 * this.getFilmHeight() / vExtentSlope;

  }

  /** The vertical field of view in degrees considering zoom. */
  getEffectiveFOV(): number {

    return RAD2DEG * 2 * Math.atan(
      Math.tan( DEG2RAD * 0.5 * this.fov ) / this.zoom );

  }

  getFilmWidth(): number {

    // film not completely covered in portrait format (aspect < 1)
    return this.filmGauge * Math.min( this.aspect, 1 );

  }

  getFilmHeight(): number {

    // film not completely covered in landscape format (aspect > 1)
    return this.filmGauge / Math.max( this.aspect, 1 );

  }

  /** The lower-left and upper-right corners of the viewable rectangle at `distance`, written into `minTarget` and `maxTarget`. */
  getViewBounds( distance: number, minTarget: Vector2, maxTarget: Vector2 ): void {

    _v3.set( - 1, - 1, 0.5 ).applyMatrix4( this.projectionMatrixInverse );

    minTarget.set( _v3.x, _v3.y ).multiplyScalar( - distance / _v3.z );

    _v3.set( 1, 1, 0.5 ).applyMatrix4( this.projectionMatrixInverse );

    maxTarget.set( _v3.x, _v3.y ).multiplyScalar( - distance / _v3.z );

  }

  /** The width (x) and height (y) of the viewable rectangle at `distance`. */
  getViewSize( distance: number, target: Vector2 ): Vector2 {

    this.getViewBounds( distance, _minTarget, _maxTarget );

    return target.subVectors( _maxTarget, _minTarget );

  }

  /**
   * Sets an offset in a larger frustum, for multi-window or multi-monitor setups (see three.js for a 3x2 monitor example).
   */
  setViewOffset( fullWidth: number, fullHeight: number, x: number, y: number, width: number, height: number ): void {

    this.aspect = fullWidth / fullHeight;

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

    const near = this.near;
    let top = near * Math.tan( DEG2RAD * 0.5 * this.fov ) / this.zoom;
    let height = 2 * top;
    let width = this.aspect * height;
    let left = - 0.5 * width;
    const view = this.view;

    if ( this.view !== null && this.view.enabled ) {

      const fullWidth = view!.fullWidth,
        fullHeight = view!.fullHeight;

      left += view!.offsetX * width / fullWidth;
      top -= view!.offsetY * height / fullHeight;
      width *= view!.width / fullWidth;
      height *= view!.height / fullHeight;

    }

    const skew = this.filmOffset;
    if ( skew !== 0 ) left += near * skew / this.getFilmWidth();

    this.projectionMatrix.makePerspective( left, left + width, top, top - height, near, this.far, this.coordinateSystem, this.reversedDepth );

    this.projectionMatrixInverse.copy( this.projectionMatrix ).invert();

  }

  override toJSON( meta?: JSONMeta | string ): PerspectiveCameraJSON {

    const data = super.toJSON( meta ) as PerspectiveCameraJSON;

    data.object.fov = this.fov;
    data.object.zoom = this.zoom;

    data.object.near = this.near;
    data.object.far = this.far;
    data.object.focus = this.focus;

    data.object.aspect = this.aspect;

    if ( this.view !== null ) data.object.view = Object.assign( {}, this.view );

    data.object.filmGauge = this.filmGauge;
    data.object.filmOffset = this.filmOffset;

    return data;

  }

}
