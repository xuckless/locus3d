// Abstract base class of the cameras; behaviour-identical to three.js Camera.
// Translated from three.js r187 src/cameras/Camera.js

import { WebGLCoordinateSystem } from '../constants.ts';
import type { CoordinateSystem } from '../constants.ts';
import { Object3D } from '../core/Object3D.ts';
import type { Object3DEventMap } from '../core/Object3D.ts';
import { node } from '../core/object-state.ts';
import { Matrix4 } from '../math/Matrix4.ts';
import type { Vector4 } from '../math/Vector4.ts';
import { Quaternion } from '../math/Quaternion.ts';
import { Vector3 } from '../math/Vector3.ts';
import { registerUpdateHook } from '../core/update-hooks.ts';

// three repeats this body in updateMatrixWorld and updateWorldMatrix; deferred renders run it as an update hook.
const _position = new Vector3();
const _quaternion = new Quaternion();
const _scale = new Vector3();

/** The body three repeats in Camera.updateMatrixWorld and Camera.updateWorldMatrix. */
const updateMatrixWorldInverse = ( camera: Camera ): void => {

  // exclude scale from view matrix to be glTF conform

  camera.matrixWorld.decompose( _position, _quaternion, _scale );

  if ( _scale.x === 1 && _scale.y === 1 && _scale.z === 1 ) {

    camera.matrixWorldInverse.copy( camera.matrixWorld ).invert();

  } else {

    camera.matrixWorldInverse.compose( _position, _quaternion, _scale.set( 1, 1, 1 ) ).invert();

  }

};

export class Camera<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {

  declare readonly isCamera: true;
  declare matrixWorldInverse: Matrix4;
  declare projectionMatrix: Matrix4;
  declare projectionMatrixInverse: Matrix4;
  declare coordinateSystem: CoordinateSystem;
  /** Not set by the constructor; ArrayCamera sub cameras carry it. */
  declare viewport?: Vector4;
  declare _reversedDepth: boolean;

  constructor() {

    super();

    node( this ).kind = 'Camera';
    registerUpdateHook( this, 'after', updateMatrixWorldInverse ); // deferred renders (core/update-hooks.ts)

    this.isCamera = true;

    this.type = 'Camera';

    this.matrixWorldInverse = new Matrix4();

    this.projectionMatrix = new Matrix4();

    this.projectionMatrixInverse = new Matrix4();

    this.coordinateSystem = WebGLCoordinateSystem;

    this._reversedDepth = false;

  }

  /** Whether the camera uses a reversed depth buffer. */
  get reversedDepth(): boolean {

    return this._reversedDepth;

  }

  override copy( source: Camera, recursive?: boolean ): this {

    super.copy( source, recursive );

    this.matrixWorldInverse.copy( source.matrixWorldInverse );

    this.projectionMatrix.copy( source.projectionMatrix );
    this.projectionMatrixInverse.copy( source.projectionMatrixInverse );

    this.coordinateSystem = source.coordinateSystem;

    return this;

  }

  /** A camera looks down its local, negative z-axis, unlike other objects. */
  override getWorldDirection( target: Vector3 ): Vector3 {

    return super.getWorldDirection( target ).negate();

  }

  override updateMatrixWorld( force?: boolean ): void {

    super.updateMatrixWorld( force );

    updateMatrixWorldInverse( this );

  }

  override updateWorldMatrix( updateParents: boolean, updateChildren: boolean, force = false ): void {

    super.updateWorldMatrix( updateParents, updateChildren, force );

    updateMatrixWorldInverse( this );

  }

  override clone(): this {

    return new ( this.constructor as new () => this )().copy( this );

  }

}
