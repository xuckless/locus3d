// Circular arc curve (an EllipseCurve with equal radii); behaviour-identical to three.js ArcCurve.
// Translated from three.js r187 src/extras/curves/ArcCurve.js

import { EllipseCurve } from './EllipseCurve.ts';

export class ArcCurve extends EllipseCurve {

  declare readonly isArcCurve: true;
  declare readonly type: string | 'ArcCurve';

  constructor( aX?: number, aY?: number, aRadius?: number, aStartAngle?: number, aEndAngle?: number, aClockwise?: boolean ) {

    super( aX, aY, aRadius, aRadius, aStartAngle, aEndAngle, aClockwise );

    this.isArcCurve = true;

    this.type = 'ArcCurve';

  }

}
