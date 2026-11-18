// A continuous line that connects back to its start; behaviour-identical to three.js LineLoop.
// Translated from three.js r187 src/objects/LineLoop.js

import { Line } from './Line.ts';
import type { BufferGeometry } from '../core/BufferGeometry.ts';
import type { Object3DEventMap } from '../core/Object3D.ts';
import type { Material } from '../materials/Material.ts';

export class LineLoop<
  TGeometry extends BufferGeometry = BufferGeometry,
  TMaterial extends Material | Material[] = Material | Material[],
  TEventMap extends Object3DEventMap = Object3DEventMap,
> extends Line<TGeometry, TMaterial, TEventMap> {

  declare readonly isLineLoop: true;

  constructor( geometry?: TGeometry, material?: TMaterial ) {

    super( geometry, material );

    this.isLineLoop = true;

    this.type = 'LineLoop';

  }

}
