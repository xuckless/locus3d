// Base class of the light shadows: shadow camera, map size and bias, and the matrices that sample the shadow map;
// behaviour-identical to three.js LightShadow.
// Translated from three.js r187 src/lights/LightShadow.js

import type { Camera } from '../cameras/Camera.ts';
import { UnsignedByteType, WebGPUCoordinateSystem } from '../constants.ts';
import type { TextureDataType } from '../constants.ts';
import type { Object3D, Object3DJSONObject } from '../core/Object3D.ts';
import type { RenderTarget } from '../core/RenderTarget.ts';
import { Frustum } from '../math/Frustum.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import { Vector2 } from '../math/Vector2.ts';
import type { Vector2Tuple } from '../math/Vector2.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Vector4 } from '../math/Vector4.ts';
import type { Light } from './Light.ts';

export interface LightShadowJSON {
  intensity?: number;
  bias?: number;
  normalBias?: number;
  radius?: number;
  blurSamples?: number;
  mapSize?: Vector2Tuple;
  mapType?: TextureDataType;
  camera: Omit<Object3DJSONObject, 'matrix'>;
}

const _projScreenMatrix = /*@__PURE__*/ new Matrix4();
const _lightPositionWorld = /*@__PURE__*/ new Vector3();
const _lookTarget = /*@__PURE__*/ new Vector3();

export abstract class LightShadow<TCamera extends Camera = Camera> {

  declare camera: TCamera;
  declare intensity: number;
  declare bias: number;
  /** A node graph value; the node system is not ported, and @types/three's Node is only assignable from `any`. */
  declare biasNode: any | null; // eslint-disable-line @typescript-eslint/no-explicit-any
  declare normalBias: number;
  declare radius: number;
  declare blurSamples: number;
  declare mapSize: Vector2;
  declare mapType: TextureDataType;
  declare map: RenderTarget | null;
  declare mapPass: RenderTarget | null;
  declare matrix: Matrix4;
  declare autoUpdate: boolean;
  declare needsUpdate: boolean;
  declare _frustum: Frustum;
  declare _frameExtents: Vector2;
  declare _viewportCount: number;
  declare _viewports: Vector4[];

  constructor( camera: TCamera ) {

    this.camera = camera;

    this.intensity = 1;

    this.bias = 0;
    this.biasNode = null;
    this.normalBias = 0;
    this.radius = 1;
    this.blurSamples = 8;

    this.mapSize = new Vector2( 512, 512 );
    this.mapType = UnsignedByteType;

    this.map = null;
    this.mapPass = null;
    this.matrix = new Matrix4();

    this.autoUpdate = true;
    this.needsUpdate = false;

    this._frustum = new Frustum();
    this._frameExtents = new Vector2( 1, 1 );

    this._viewportCount = 1;

    this._viewports = [

      new Vector4( 0, 0, 1, 1 )

    ];

  }

  getViewportCount(): number {

    return this._viewportCount;

  }

  getCamera( /* viewportIndex */ ): TCamera {

    return this.camera;

  }

  getFrustum(): Frustum {

    return this._frustum;

  }

  updateMatrices( light: Light ): void {

    const shadowCamera = this.camera;
    const lightWithTarget = light as Light & { target: Object3D };

    _lightPositionWorld.setFromMatrixPosition( light.matrixWorld );
    shadowCamera.position.copy( _lightPositionWorld );

    _lookTarget.setFromMatrixPosition( lightWithTarget.target.matrixWorld );
    shadowCamera.lookAt( _lookTarget );
    shadowCamera.updateMatrixWorld();

    this._updateMatrix( shadowCamera, this.matrix, this._frustum );

  }

  _updateMatrix( shadowCamera: Camera, shadowMatrix: Matrix4, frustum: Frustum, viewport?: Vector4 ): void {

    _projScreenMatrix.multiplyMatrices( shadowCamera.projectionMatrix, shadowCamera.matrixWorldInverse );
    frustum.setFromProjectionMatrix( _projScreenMatrix, shadowCamera.coordinateSystem, shadowCamera.reversedDepth );

    const frameExtents = this._frameExtents;

    const scaleX = viewport ? viewport.z / frameExtents.x : 1;
    const scaleY = viewport ? viewport.w / frameExtents.y : 1;
    const offsetX = viewport ? viewport.x / frameExtents.x : 0;
    const offsetY = viewport ? viewport.y / frameExtents.y : 0;

    if ( shadowCamera.coordinateSystem === WebGPUCoordinateSystem || shadowCamera.reversedDepth ) {

      shadowMatrix.set(
        0.5 * scaleX, 0.0, 0.0, 0.5 * scaleX + offsetX,
        0.0, 0.5 * scaleY, 0.0, 0.5 * scaleY + offsetY,
        0.0, 0.0, 1.0, 0.0, // Identity Z (preserving the correct [0, 1] range from the projection matrix)
        0.0, 0.0, 0.0, 1.0
      );

    } else {

      shadowMatrix.set(
        0.5 * scaleX, 0.0, 0.0, 0.5 * scaleX + offsetX,
        0.0, 0.5 * scaleY, 0.0, 0.5 * scaleY + offsetY,
        0.0, 0.0, 0.5, 0.5,
        0.0, 0.0, 0.0, 1.0
      );

    }

    shadowMatrix.multiply( _projScreenMatrix );

  }

  getViewport( viewportIndex: number ): Vector4 {

    return this._viewports[ viewportIndex ]!;

  }

  getFrameExtents(): Vector2 {

    return this._frameExtents;

  }

  dispose(): void {

    if ( this.map ) {

      this.map.dispose();

    }

    if ( this.mapPass ) {

      this.mapPass.dispose();

    }

  }

  copy( source: LightShadow ): this {

    this.camera = source.camera.clone() as unknown as TCamera;

    this.intensity = source.intensity;
    this.bias = source.bias;
    this.radius = source.radius;

    this.autoUpdate = source.autoUpdate;
    this.needsUpdate = source.needsUpdate;
    this.normalBias = source.normalBias;
    this.blurSamples = source.blurSamples;

    this.mapSize.copy( source.mapSize );

    this.mapType = source.mapType;

    this.biasNode = source.biasNode;

    return this;

  }

  clone(): this {

    return new ( this.constructor as new () => this )().copy( this );

  }

  toJSON(): LightShadowJSON {

    const object: Partial<LightShadowJSON> = {};

    object.intensity = this.intensity;
    object.bias = this.bias;
    object.normalBias = this.normalBias;
    object.radius = this.radius;
    object.blurSamples = this.blurSamples;
    object.mapSize = this.mapSize.toArray();
    object.mapType = this.mapType;

    object.camera = this.camera.toJSON( false as never ).object;
    delete ( object.camera as Partial<Object3DJSONObject> ).matrix;

    return object as LightShadowJSON;

  }

}
