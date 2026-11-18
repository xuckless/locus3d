// A bone of a Skeleton: a plain Object3D marked as a joint; behaviour-identical to three.js Bone.
// Translated from three.js r187 src/objects/Bone.js

import { Object3D } from '../core/Object3D.ts';
import type { Object3DEventMap } from '../core/Object3D.ts';

export class Bone<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {

  declare readonly isBone: true;

  constructor() {

    super();

    this.isBone = true;

    this.type = 'Bone';

  }

}
