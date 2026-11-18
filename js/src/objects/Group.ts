// Group: an Object3D that only groups children; behaviour-identical to three.js r187 src/objects/Group.js.
import { Object3D, type Object3DEventMap } from '../core/Object3D.ts';

export class Group<TEventMap extends Object3DEventMap = Object3DEventMap> extends Object3D<TEventMap> {
  declare readonly isGroup: true;

  constructor() {
    super();
    (this as { isGroup: boolean }).isGroup = true;
    this.type = 'Group';
  }
}
