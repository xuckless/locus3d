// A group whose clipping planes apply to its descendants; behaviour-identical to three.js ClippingGroup.
// Translated from three.js r187 src/objects/ClippingGroup.js

import { Group } from './Group.ts';
import type { Plane } from '../math/Plane.ts';

export class ClippingGroup extends Group {

  declare readonly isClippingGroup: true;
  declare clippingPlanes: Plane[];
  declare enabled: boolean;
  declare clipIntersection: boolean;
  declare clipShadows: boolean;

  constructor() {

    super();

    this.isClippingGroup = true;

    this.clippingPlanes = [];

    this.enabled = true;

    this.clipIntersection = false;

    this.clipShadows = false;

  }

}
