// An arrow for visualizing directions; behaviour-identical to three.js ArrowHelper.
// Translated from three.js r187 src/helpers/ArrowHelper.js

import { Float32BufferAttribute } from '../core/BufferAttribute.ts';
import { BufferGeometry } from '../core/BufferGeometry.ts';
import { Object3D } from '../core/Object3D.ts';
import { ConeGeometry } from '../geometries/ConeGeometry.ts';
import { LineBasicMaterial } from '../materials/LineBasicMaterial.ts';
import { MeshBasicMaterial } from '../materials/MeshBasicMaterial.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Vector3 } from '../math/Vector3.ts';
import { Line } from '../objects/Line.ts';
import { Mesh } from '../objects/Mesh.ts';

const _axis = /*@__PURE__*/ new Vector3();

let _lineGeometry: BufferGeometry | undefined, _coneGeometry: ConeGeometry | undefined;

export class ArrowHelper extends Object3D {

  /** The line part of the arrow helper. */
  declare line: Line;
  /** The cone part of the arrow helper. */
  declare cone: Mesh;

  constructor(
    dir: Vector3 = new Vector3( 0, 0, 1 ),
    origin: Vector3 = new Vector3( 0, 0, 0 ),
    length = 1,
    color: ColorRepresentation = 0xffff00,
    headLength: number = length * 0.2,
    headWidth: number = headLength * 0.2,
  ) {

    super();

    this.type = 'ArrowHelper';

    if ( _lineGeometry === undefined ) {

      _lineGeometry = new BufferGeometry();
      _lineGeometry.setAttribute( 'position', new Float32BufferAttribute( [ 0, 0, 0, 0, 1, 0 ], 3 ) );

      _coneGeometry = new ConeGeometry( 0.5, 1, 5, 1 );
      _coneGeometry.translate( 0, - 0.5, 0 );

    }

    this.position.copy( origin );

    this.line = new Line( _lineGeometry, new LineBasicMaterial( { color: color, toneMapped: false } ) );
    this.line.matrixAutoUpdate = false;
    this.add( this.line );

    this.cone = new Mesh( _coneGeometry, new MeshBasicMaterial( { color: color, toneMapped: false } ) );
    this.cone.matrixAutoUpdate = false;
    this.add( this.cone );

    this.setDirection( dir );
    this.setLength( length, headLength, headWidth );

  }

  /** Sets the direction of the helper; `dir` is assumed to be normalized. */
  setDirection( dir: Vector3 ): void {

    if ( dir.y > 0.99999 ) {

      this.quaternion.set( 0, 0, 0, 1 );

    } else if ( dir.y < - 0.99999 ) {

      this.quaternion.set( 1, 0, 0, 0 );

    } else {

      _axis.set( dir.z, 0, - dir.x ).normalize();

      const radians = Math.acos( dir.y );

      this.quaternion.setFromAxisAngle( _axis, radians );

    }

  }

  setLength( length: number, headLength: number = length * 0.2, headWidth: number = headLength * 0.2 ): void {

    this.line.scale.set( 1, Math.max( 0.0001, length - headLength ), 1 ); // see #17458
    this.line.updateMatrix();

    this.cone.scale.set( headWidth, headLength, headWidth );
    this.cone.position.y = length;
    this.cone.updateMatrix();

  }

  setColor( color: ColorRepresentation ): void {

    ( this.line.material as LineBasicMaterial ).color.set( color );
    ( this.cone.material as MeshBasicMaterial ).color.set( color );

  }

  override copy( source: ArrowHelper ): this {

    super.copy( source, false );

    this.line.copy( source.line );
    this.cone.copy( source.cone );

    return this;

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.line.geometry.dispose();
    ( this.line.material as LineBasicMaterial ).dispose();
    this.cone.geometry.dispose();
    ( this.cone.material as MeshBasicMaterial ).dispose();

  }

}
