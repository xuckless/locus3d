// A perspective camera made of sub cameras, to render a scene once per viewport (e.g. VR); behaviour-identical to three.js ArrayCamera.
// Translated from three.js r187 src/cameras/ArrayCamera.js

import type { Object3DEventMap } from '../core/Object3D.ts';
import { PerspectiveCamera } from './PerspectiveCamera.ts';

export class ArrayCamera<TEventMap extends Object3DEventMap = Object3DEventMap> extends PerspectiveCamera<TEventMap> {

  declare readonly isArrayCamera: true;
  declare readonly isMultiViewCamera: boolean;
  declare cameras: PerspectiveCamera[];
  declare perCameraFrustumCulled: boolean;

  constructor( array: PerspectiveCamera[] = [] ) {

    super();

    this.isArrayCamera = true;

    this.isMultiViewCamera = false;

    this.cameras = array;

    this.perCameraFrustumCulled = false;

  }

}
