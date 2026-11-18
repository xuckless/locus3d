// Visualizes a PointLight with a wireframe sphere; behaviour-identical to three.js PointLightHelper.
// Translated from three.js r187 src/helpers/PointLightHelper.js

import { SphereGeometry } from '../geometries/SphereGeometry.ts';
import type { PointLight } from '../lights/PointLight.ts';
import { MeshBasicMaterial } from '../materials/MeshBasicMaterial.ts';
import type { ColorRepresentation } from '../math/Color.ts';
import { Mesh } from '../objects/Mesh.ts';

export class PointLightHelper extends Mesh {

  /** The light being visualized. */
  declare light: PointLight;
  /** The color parameter passed in the constructor; if undefined, the helper takes the color of the light. */
  declare color: ColorRepresentation | undefined;

  constructor( light: PointLight, sphereSize?: number, color?: ColorRepresentation ) {

    const geometry = new SphereGeometry( sphereSize, 4, 2 );
    const material = new MeshBasicMaterial( { wireframe: true, fog: false, toneMapped: false } );

    super( geometry, material );

    this.light = light;

    this.color = color;

    this.type = 'PointLightHelper';

    this.matrix = this.light.matrixWorld;
    this.matrixAutoUpdate = false;

    this.update();

    /*
    // TODO: delete this comment?
    const distanceGeometry = new THREE.IcosahedronGeometry( 1, 2 );
    const distanceMaterial = new THREE.MeshBasicMaterial( { color: hexColor, fog: false, wireframe: true, opacity: 0.1, transparent: true } );

    this.lightSphere = new THREE.Mesh( bulbGeometry, bulbMaterial );
    this.lightDistance = new THREE.Mesh( distanceGeometry, distanceMaterial );

    const d = light.distance;

    if ( d === 0.0 ) {

      this.lightDistance.visible = false;

    } else {

      this.lightDistance.scale.set( d, d, d );

    }

    this.add( this.lightDistance );
    */

  }

  /** Frees the GPU-related resources allocated by this instance. */
  override dispose(): void {

    super.dispose();

    this.geometry.dispose();
    ( this.material as MeshBasicMaterial ).dispose();

  }

  /** Updates the helper to match the position and the color of the light being visualized. */
  update(): void {

    this.matrixWorldNeedsUpdate = true;

    this.light.updateWorldMatrix( true, false );

    if ( this.color !== undefined ) {

      ( this.material as MeshBasicMaterial ).color.set( this.color );

    } else {

      ( this.material as MeshBasicMaterial ).color.copy( this.light.color );

    }

    /*
    const d = this.light.distance;

    if ( d === 0.0 ) {

      this.lightDistance.visible = false;

    } else {

      this.lightDistance.visible = true;
      this.lightDistance.scale.set( d, d, d );

    }
    */

  }

}
