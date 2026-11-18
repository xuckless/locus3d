// Object3D: the scene-graph base class, behaviour-identical to three.js r187 src/core/Object3D.js. Transforms live in
// engine memory once bound (ObjectVector3/ObjectQuaternion); matrices follow the deferred world-matrix design in
// world-matrix.ts; binding and engine records are object-binding.ts. Internal state is one non-enumerable `_n`.
import { Euler } from '../math/Euler.ts';
import { Matrix3 } from '../math/Matrix3.ts';
import { Matrix4, type Matrix4Tuple } from '../math/Matrix4.ts';
import { generateUUID } from '../math/MathUtils.ts';
import { Quaternion } from '../math/Quaternion.ts';
import { Vector3, type Vector3Tuple } from '../math/Vector3.ts';
import { error } from '../utils.ts';
import { EventDispatcher } from './EventDispatcher.ts';
import { Layers } from './Layers.ts';
import { rehome, writeNode } from './object-binding.ts';
import { createNodeState, node, type NodeState } from './object-state.ts';
import { createObjectQuaternion } from './ObjectQuaternion.ts';
import { createObjectVector3 } from './ObjectVector3.ts';
import { createTrackedLayers, TRACKED_ACCESSORS, tracksRenderFields } from './render-tracking.ts';
import { createDetachedStorage, DETACHED_LAYOUT } from './transform-storage.ts';
import {
  accessMatrices, CLOCK, ensureMatrix, ensureMatrixWorld, expose, PIVOTS, resolveSubtree, rootOf, settle, settleSubtree,
} from './world-matrix.ts';

/* eslint-disable @typescript-eslint/no-explicit-any -- three's JSON and callback signatures are untyped */

/**
 * Events of an Object3D. `child` is `any` (it is an Object3D) so that listener types stay compatible in both directions
 * with @types/three, whose Object3D differs from this one only in math classes' internal fields.
 */
export interface Object3DEventMap {
  added: {};
  removed: {};
  childadded: { child: any };
  childremoved: { child: any };
  dispose: {};
}

export interface Object3DJSONObject {
  uuid: string;
  type: string;
  name?: string;
  castShadow?: boolean;
  receiveShadow?: boolean;
  visible?: boolean;
  frustumCulled?: boolean;
  renderOrder?: number;
  static?: boolean;
  userData?: Record<string, unknown>;
  layers: number;
  matrix: Matrix4Tuple;
  up: Vector3Tuple;
  pivot?: Vector3Tuple;
  matrixAutoUpdate?: boolean;
  material?: string | string[];
  children?: string[];
  animations?: string[];
  [key: string]: any;
}

export interface Object3DJSON {
  metadata?: { version: number; type: string; generator: string };
  object: Object3DJSONObject;
  [key: string]: any;
}

export type JSONMeta = Record<'geometries' | 'materials' | 'textures' | 'images' | 'shapes' | 'skeletons' | 'animations' | 'nodes', Record<string, any>>;

let _object3DId = 0;

const _v1 = new Vector3();
const _q1 = new Quaternion();
const _m1 = new Matrix4();
const _target = new Vector3();
const _position = new Vector3();
const _scale = new Vector3();
const _quaternion = new Quaternion();
const _xAxis = new Vector3(1, 0, 0);
const _yAxis = new Vector3(0, 1, 0);
const _zAxis = new Vector3(0, 0, 1);

const _addedEvent = { type: 'added' } as const;
const _removedEvent = { type: 'removed' } as const;
const _childaddedEvent: { type: 'childadded'; child: Object3D | null } = { type: 'childadded', child: null };
const _childremovedEvent: { type: 'childremoved'; child: Object3D | null } = { type: 'childremoved', child: null };

type Self = Object3D & { _n: NodeState };

/** Keeps a parent's list of matrixAutoUpdate=false children (the region a deferred update visits eagerly). */
const setManual = (parent: Object3D | null, child: Object3D, manual: boolean): void => {
  if (parent === null) return;
  const p = node(parent);
  if (manual) (p.manual ??= new Set()).add(child);
  else p.manual?.delete(child);
};

/** The structure-change step before `child` leaves its tree: settle what is pending there. */
const beforeMove = (child: Object3D): void => {
  if (node(rootOf(child)).deferred > 0) settleSubtree(child);
};

/** The structure-change step after `child` joined or left a parent. */
const afterMove = (child: Object3D): void => {
  CLOCK.structure++;
  resolveSubtree(child);
  rehome(child);
};

const link = (parent: Object3D, child: Object3D): void => {
  beforeMove(child);
  child.parent = parent;
  parent.children.push(child);
  setManual(parent, child, !node(child).matrixAutoUpdate);
  afterMove(child);
};

const unlink = (parent: Object3D, child: Object3D, index: number): void => {
  beforeMove(child);
  child.parent = null;
  parent.children.splice(index, 1);
  setManual(parent, child, false);
  afterMove(child);
};

/** Own accessors that stand in for three's data properties of the same names (enumerable unless three hides them). */
const ACCESSORS: Record<string, PropertyDescriptor & ThisType<Self>> = {
  matrix: {
    enumerable: true, configurable: true,
    get() { accessMatrices(this); return ensureMatrix(this); },
    set(value: Matrix4) { accessMatrices(this); this._n.matrix = value; },
  },
  matrixWorld: {
    enumerable: true, configurable: true,
    get() { accessMatrices(this); return ensureMatrixWorld(this); },
    set(value: Matrix4) { accessMatrices(this); this._n.matrixWorld = value; },
  },
  modelViewMatrix: { get() { return (this._n.modelViewMatrix ??= new Matrix4()); } },
  normalMatrix: { get() { return (this._n.normalMatrix ??= new Matrix3()); } },
  matrixAutoUpdate: {
    enumerable: true, configurable: true,
    get() { return this._n.matrixAutoUpdate; },
    set(value: boolean) {
      const n = this._n;
      if (Boolean(value) !== Boolean(n.matrixAutoUpdate)) {
        // Which descendants are forced changes: bring the subtree up to date under the old flags first.
        if (node(rootOf(this)).deferred > 0) settleSubtree(this);
        setManual(this.parent, this, !value);
        CLOCK.structure++;
        if (!value && n.binding !== null) {
          expose(this); // the engine now takes this object's matrix from main
          n.binding.forceLocal = true;
        }
      }
      n.matrixAutoUpdate = value;
      writeNode(this);
    },
  },
  matrixWorldAutoUpdate: {
    enumerable: true, configurable: true,
    get() { return this._n.matrixWorldAutoUpdate; },
    set(value: boolean) { settle(this); this._n.matrixWorldAutoUpdate = value; writeNode(this); },
  },
  matrixWorldNeedsUpdate: {
    enumerable: true, configurable: true,
    get() { settle(this); return this._n.matrixWorldNeedsUpdate; },
    set(value: boolean) { settle(this); this._n.matrixWorldNeedsUpdate = value; },
  },
  visible: {
    enumerable: true, configurable: true,
    get() { return this._n.visible; },
    set(value: boolean) { this._n.visible = value; writeNode(this); },
  },
  pivot: {
    enumerable: true, configurable: true,
    get() { return this._n.pivot; },
    set(value: Vector3 | null) {
      settle(this);
      const n = this._n;
      n.pivot = value;
      if (value === null) PIVOTS.delete(this); else PIVOTS.add(this);
      if (n.binding !== null) {
        expose(this);
        n.binding.forceLocal = true;
      }
      writeNode(this);
    },
  },
};

const define = (o: Object3D, name: string): void => {
  Object.defineProperty(o, name, ACCESSORS[name]!);
};

export class Object3D<TEventMap extends Object3DEventMap = Object3DEventMap> extends EventDispatcher<TEventMap> {
  static DEFAULT_UP = new Vector3(0, 1, 0);
  static DEFAULT_MATRIX_AUTO_UPDATE = true;
  static DEFAULT_MATRIX_WORLD_AUTO_UPDATE = true;

  declare readonly isObject3D: true;
  declare readonly id: number;
  declare uuid: string;
  declare name: string;
  declare type: string;
  declare parent: Object3D | null;
  declare children: Object3D[];
  declare up: Vector3;
  declare readonly position: Vector3;
  declare readonly rotation: Euler;
  declare readonly quaternion: Quaternion;
  declare readonly scale: Vector3;
  declare readonly modelViewMatrix: Matrix4;
  declare readonly normalMatrix: Matrix3;
  declare matrix: Matrix4;
  declare matrixWorld: Matrix4;
  declare matrixAutoUpdate: boolean;
  declare matrixWorldAutoUpdate: boolean;
  declare matrixWorldNeedsUpdate: boolean;
  declare layers: Layers;
  declare visible: boolean;
  declare castShadow: boolean;
  declare receiveShadow: boolean;
  declare frustumCulled: boolean;
  declare renderOrder: number;
  declare animations: any[];
  declare customDepthMaterial?: any;
  declare customDistanceMaterial?: any;
  declare static: boolean;
  declare userData: Record<string, any>;
  declare pivot: Vector3 | null;

  constructor() {
    super();
    const n = createNodeState(this, Object3D.DEFAULT_MATRIX_AUTO_UPDATE, Object3D.DEFAULT_MATRIX_WORLD_AUTO_UPDATE);
    Object.defineProperty(this, '_n', { value: n });
    (this as { isObject3D: boolean }).isObject3D = true;
    Object.defineProperty(this, 'id', { value: _object3DId++ });
    this.uuid = generateUUID();
    this.name = '';
    this.type = 'Object3D';
    this.parent = null;
    this.children = [];
    this.up = Object3D.DEFAULT_UP.clone();

    const storage = createDetachedStorage();
    const position = createObjectVector3(storage, DETACHED_LAYOUT.position);
    const rotation = new Euler();
    const quaternion = createObjectQuaternion(storage, DETACHED_LAYOUT.quaternion);
    const scale = createObjectVector3(storage, DETACHED_LAYOUT.scale);
    rotation._onChange(() => { quaternion.setFromEuler(rotation, false); });
    quaternion._onChange(() => { rotation.setFromQuaternion(quaternion, undefined, false); });
    Object.defineProperties(this, {
      position: { configurable: true, enumerable: true, value: position },
      rotation: { configurable: true, enumerable: true, value: rotation },
      quaternion: { configurable: true, enumerable: true, value: quaternion },
      scale: { configurable: true, enumerable: true, value: scale },
    });
    define(this, 'modelViewMatrix');
    define(this, 'normalMatrix');
    define(this, 'matrix');
    define(this, 'matrixWorld');
    define(this, 'matrixAutoUpdate');
    define(this, 'matrixWorldAutoUpdate');
    define(this, 'matrixWorldNeedsUpdate');
    // Classes that draw (Mesh) track these three fields: shared accessors at the same key positions (render-tracking.ts).
    const tracked = tracksRenderFields(this);
    if (tracked) {
      n.layers = createTrackedLayers(this);
      Object.defineProperty(this, 'layers', TRACKED_ACCESSORS.layers);
    } else {
      this.layers = new Layers();
    }
    define(this, 'visible');
    this.castShadow = false;
    this.receiveShadow = false;
    if (tracked) {
      Object.defineProperty(this, 'frustumCulled', TRACKED_ACCESSORS.frustumCulled);
      Object.defineProperty(this, 'renderOrder', TRACKED_ACCESSORS.renderOrder);
    } else {
      this.frustumCulled = true;
      this.renderOrder = 0;
    }
    this.animations = [];
    this.customDepthMaterial = undefined;
    this.customDistanceMaterial = undefined;
    this.static = false;
    this.userData = {};
    define(this, 'pivot');
  }

  // three declares these callbacks without parameters (their arities are 0); the signatures follow @types/three.
  onBeforeShadow(...args: [renderer: any, scene: any, camera: any, shadowCamera: any, geometry: any, depthMaterial: any, group: any]): void;
  onBeforeShadow(): void {}
  onAfterShadow(...args: [renderer: any, scene: any, camera: any, shadowCamera: any, geometry: any, depthMaterial: any, group: any]): void;
  onAfterShadow(): void {}
  onBeforeRender(...args: [renderer: any, scene: any, camera: any, geometry: any, material: any, group: any]): void;
  onBeforeRender(): void {}
  onAfterRender(...args: [renderer: any, scene: any, camera: any, geometry: any, material: any, group: any]): void;
  onAfterRender(): void {}

  applyMatrix4(matrix: Matrix4): void {
    if (this.matrixAutoUpdate) this.updateMatrix();
    this.matrix.premultiply(matrix);
    this.matrix.decompose(this.position, this.quaternion, this.scale);
    if (this.pivot !== null) {
      // the matrix maps the pivot to position + pivot, see updateMatrix()
      this.position.copy(this.pivot).applyMatrix4(this.matrix).sub(this.pivot);
    }
  }

  applyQuaternion(q: Quaternion): this {
    this.quaternion.premultiply(q);
    return this;
  }

  setRotationFromAxisAngle(axis: Vector3, angle: number): void {
    this.quaternion.setFromAxisAngle(axis, angle);
  }

  setRotationFromEuler(euler: Euler): void {
    this.quaternion.setFromEuler(euler, true);
  }

  setRotationFromMatrix(m: Matrix4): void {
    this.quaternion.setFromRotationMatrix(m);
  }

  setRotationFromQuaternion(q: Quaternion): void {
    this.quaternion.copy(q);
  }

  rotateOnAxis(axis: Vector3, angle: number): this {
    _q1.setFromAxisAngle(axis, angle);
    this.quaternion.multiply(_q1);
    return this;
  }

  rotateOnWorldAxis(axis: Vector3, angle: number): this {
    _q1.setFromAxisAngle(axis, angle);
    this.quaternion.premultiply(_q1);
    return this;
  }

  rotateX(angle: number): this {
    return this.rotateOnAxis(_xAxis, angle);
  }

  rotateY(angle: number): this {
    return this.rotateOnAxis(_yAxis, angle);
  }

  rotateZ(angle: number): this {
    return this.rotateOnAxis(_zAxis, angle);
  }

  translateOnAxis(axis: Vector3, distance: number): this {
    _v1.copy(axis).applyQuaternion(this.quaternion);
    this.position.add(_v1.multiplyScalar(distance));
    return this;
  }

  translateX(distance: number): this {
    return this.translateOnAxis(_xAxis, distance);
  }

  translateY(distance: number): this {
    return this.translateOnAxis(_yAxis, distance);
  }

  translateZ(distance: number): this {
    return this.translateOnAxis(_zAxis, distance);
  }

  localToWorld(vector: Vector3): Vector3 {
    this.updateWorldMatrix(true, false);
    return vector.applyMatrix4(this.matrixWorld);
  }

  worldToLocal(vector: Vector3): Vector3 {
    this.updateWorldMatrix(true, false);
    return vector.applyMatrix4(_m1.copy(this.matrixWorld).invert());
  }

  lookAt(vector: Vector3): void;
  lookAt(x: number, y: number, z: number): void;
  lookAt(x: Vector3 | number, y?: number, z?: number): void {
    if ((x as Vector3).isVector3) _target.copy(x as Vector3);
    else _target.set(x as number, y!, z);
    const parent = this.parent;
    this.updateWorldMatrix(true, false);
    _position.setFromMatrixPosition(this.matrixWorld);
    const self = this as unknown as { isCamera?: boolean; isLight?: boolean };
    if (self.isCamera || self.isLight) _m1.lookAt(_position, _target, this.up);
    else _m1.lookAt(_target, _position, this.up);
    this.quaternion.setFromRotationMatrix(_m1);
    if (parent) {
      _m1.extractRotation(parent.matrixWorld);
      _q1.setFromRotationMatrix(_m1);
      this.quaternion.premultiply(_q1.invert());
    }
  }

  add(...object: Object3D[]): this;
  add(object?: Object3D): this {
    if (arguments.length > 1) {
      for (let i = 0; i < arguments.length; i++) this.add(arguments[i]);
      return this;
    }
    const o = object;
    if (o === (this as Object3D)) {
      error('Object3D.add: object can\'t be added as a child of itself.', o);
      return this;
    }
    if (o && o.isObject3D) {
      o.removeFromParent();
      link(this, o);
      o.dispatchEvent(_addedEvent);
      _childaddedEvent.child = o;
      this.dispatchEvent(_childaddedEvent as never);
      _childaddedEvent.child = null;
    } else {
      error('Object3D.add: object not an instance of THREE.Object3D.', o);
    }
    return this;
  }

  remove(...object: Object3D[]): this;
  remove(object?: Object3D): this {
    if (arguments.length > 1) {
      for (let i = 0; i < arguments.length; i++) this.remove(arguments[i]);
      return this;
    }
    const o = object!;
    const index = this.children.indexOf(o);
    if (index !== -1) {
      unlink(this, o, index);
      o.dispatchEvent(_removedEvent);
      _childremovedEvent.child = o;
      this.dispatchEvent(_childremovedEvent as never);
      _childremovedEvent.child = null;
    }
    return this;
  }

  removeFromParent(): this {
    const parent = this.parent;
    if (parent !== null) parent.remove(this);
    return this;
  }

  clear(): this {
    return this.remove(...this.children);
  }

  attach(object: Object3D): this {
    // adds object as a child of this, while maintaining the object's world transform
    this.updateWorldMatrix(true, false);
    _m1.copy(this.matrixWorld).invert();
    if (object.parent !== null) {
      object.parent.updateWorldMatrix(true, false);
      _m1.multiply(object.parent.matrixWorld);
    }
    object.applyMatrix4(_m1);
    object.removeFromParent();
    link(this, object);
    object.updateWorldMatrix(false, true);
    object.dispatchEvent(_addedEvent);
    _childaddedEvent.child = object;
    this.dispatchEvent(_childaddedEvent as never);
    _childaddedEvent.child = null;
    return this;
  }

  getObjectById(id: number): Object3D | undefined {
    return this.getObjectByProperty('id', id);
  }

  getObjectByName(name: string): Object3D | undefined {
    return this.getObjectByProperty('name', name);
  }

  getObjectByProperty(name: string, value: any): Object3D | undefined {
    if ((this as any)[name] === value) return this;
    for (let i = 0, l = this.children.length; i < l; i++) {
      const object = this.children[i]!.getObjectByProperty(name, value);
      if (object !== undefined) return object;
    }
    return undefined;
  }

  getObjectsByProperty(name: string, value: any, result: Object3D[] = []): Object3D[] {
    if ((this as any)[name] === value) result.push(this);
    const children = this.children;
    for (let i = 0, l = children.length; i < l; i++) children[i]!.getObjectsByProperty(name, value, result);
    return result;
  }

  getWorldPosition(target: Vector3): Vector3 {
    this.updateWorldMatrix(true, false);
    return target.setFromMatrixPosition(this.matrixWorld);
  }

  getWorldQuaternion(target: Quaternion): Quaternion {
    this.updateWorldMatrix(true, false);
    this.matrixWorld.decompose(_position, target, _scale);
    return target;
  }

  getWorldScale(target: Vector3): Vector3 {
    this.updateWorldMatrix(true, false);
    this.matrixWorld.decompose(_position, _quaternion, target);
    return target;
  }

  getWorldDirection(target: Vector3): Vector3 {
    this.updateWorldMatrix(true, false);
    const e = this.matrixWorld.elements;
    return target.set(e[8], e[9], e[10]).normalize();
  }

  raycast(raycaster: any, intersects: any[]): void;
  raycast(): void {}

  intersectsFrustum(frustum: any): boolean;
  intersectsFrustum(): boolean {
    return true;
  }

  traverse(callback: (object: Object3D) => any): void {
    callback(this);
    const children = this.children;
    for (let i = 0, l = children.length; i < l; i++) children[i]!.traverse(callback);
  }

  traverseVisible(callback: (object: Object3D) => any): void {
    if (this.visible === false) return;
    callback(this);
    const children = this.children;
    for (let i = 0, l = children.length; i < l; i++) children[i]!.traverseVisible(callback);
  }

  traverseAncestors(callback: (object: Object3D) => any): void {
    const parent = this.parent;
    if (parent !== null) {
      callback(parent);
      parent.traverseAncestors(callback);
    }
  }

  updateMatrix(): void {
    this.matrix.compose(this.position, this.quaternion, this.scale);
    const pivot = this.pivot;
    if (pivot !== null) {
      const px = pivot.x, py = pivot.y, pz = pivot.z;
      const te = this.matrix.elements;
      te[12] += px - te[0] * px - te[4] * py - te[8] * pz;
      te[13] += py - te[1] * px - te[5] * py - te[9] * pz;
      te[14] += pz - te[2] * px - te[6] * py - te[10] * pz;
    }
    this.matrixWorldNeedsUpdate = true;
  }

  updateMatrixWorld(force?: boolean): void {
    if (this.matrixAutoUpdate) this.updateMatrix();
    if (this.matrixWorldNeedsUpdate || force) {
      if (this.matrixWorldAutoUpdate === true) {
        if (this.parent === null) this.matrixWorld.copy(this.matrix);
        else this.matrixWorld.multiplyMatrices(this.parent.matrixWorld, this.matrix);
      }
      this.matrixWorldNeedsUpdate = false;
      force = true;
    }
    const children = this.children;
    for (let i = 0, l = children.length; i < l; i++) children[i]!.updateMatrixWorld(force);
  }

  updateWorldMatrix(updateParents: boolean, updateChildren: boolean, force = false): void {
    const parent = this.parent;
    if (updateParents === true && parent !== null) parent.updateWorldMatrix(true, false);
    if (this.matrixAutoUpdate) this.updateMatrix();
    if (this.matrixWorldNeedsUpdate || force) {
      if (this.matrixWorldAutoUpdate === true) {
        if (this.parent === null) this.matrixWorld.copy(this.matrix);
        else this.matrixWorld.multiplyMatrices(this.parent.matrixWorld, this.matrix);
      }
      this.matrixWorldNeedsUpdate = false;
      force = true;
    }
    if (updateChildren === true) {
      const children = this.children;
      for (let i = 0, l = children.length; i < l; i++) children[i]!.updateWorldMatrix(false, true, force);
    }
  }

  toJSON(meta?: JSONMeta | string): Object3DJSON {
    // meta is a string when called from JSON.stringify
    const isRootObject = meta === undefined || typeof meta === 'string';
    const output: any = {};
    if (isRootObject) {
      meta = { geometries: {}, materials: {}, textures: {}, images: {}, shapes: {}, skeletons: {}, animations: {}, nodes: {} };
      output.metadata = { version: 4.7, type: 'Object', generator: 'Object3D.toJSON' };
    }
    const m = meta as JSONMeta;
    const self = this as any;
    const object: any = {};
    object.uuid = this.uuid;
    object.type = this.type;
    object.name = this.name;
    object.castShadow = this.castShadow;
    object.receiveShadow = this.receiveShadow;
    object.visible = this.visible;
    object.frustumCulled = this.frustumCulled;
    object.renderOrder = this.renderOrder;
    object.static = this.static;
    object.matrixAutoUpdate = this.matrixAutoUpdate;
    if (Object.keys(this.userData).length > 0) object.userData = this.userData;
    object.layers = this.layers.mask;
    object.matrix = this.matrix.toArray();
    object.up = this.up.toArray();
    if (this.pivot !== null) object.pivot = this.pivot.toArray();
    if (self.morphTargetDictionary !== undefined) object.morphTargetDictionary = Object.assign({}, self.morphTargetDictionary);
    if (self.morphTargetInfluences !== undefined) object.morphTargetInfluences = self.morphTargetInfluences.slice();
    if (self.isInstancedMesh) {
      object.type = 'InstancedMesh';
      object.count = self.count;
      object.instanceMatrix = self.instanceMatrix.toJSON();
      if (self.instanceColor !== null) object.instanceColor = self.instanceColor.toJSON();
    }
    if (self.isBatchedMesh) {
      object.type = 'BatchedMesh';
      object.perObjectFrustumCulled = self.perObjectFrustumCulled;
      object.sortObjects = self.sortObjects;
      object.drawRanges = self._drawRanges;
      object.reservedRanges = self._reservedRanges;
      object.geometryInfo = self._geometryInfo.map((info: any) => ({
        ...info,
        boundingBox: info.boundingBox ? info.boundingBox.toJSON() : undefined,
        boundingSphere: info.boundingSphere ? info.boundingSphere.toJSON() : undefined,
      }));
      object.instanceInfo = self._instanceInfo.map((info: any) => ({ ...info }));
      object.availableInstanceIds = self._availableInstanceIds.slice();
      object.availableGeometryIds = self._availableGeometryIds.slice();
      object.nextIndexStart = self._nextIndexStart;
      object.nextVertexStart = self._nextVertexStart;
      object.geometryCount = self._geometryCount;
      object.maxInstanceCount = self._maxInstanceCount;
      object.maxVertexCount = self._maxVertexCount;
      object.maxIndexCount = self._maxIndexCount;
      object.geometryInitialized = self._geometryInitialized;
      object.matricesTexture = self._matricesTexture.toJSON(m);
      object.indirectTexture = self._indirectTexture.toJSON(m);
      if (self._colorsTexture !== null) object.colorsTexture = self._colorsTexture.toJSON(m);
      if (self.boundingSphere !== null) object.boundingSphere = self.boundingSphere.toJSON();
      if (self.boundingBox !== null) object.boundingBox = self.boundingBox.toJSON();
    }
    const serialize = (library: Record<string, any>, element: any): string => {
      if (library[element.uuid] === undefined) library[element.uuid] = element.toJSON(m);
      return element.uuid;
    };
    if (self.isScene) {
      if (self.background) {
        if (self.background.isColor) object.background = self.background.toJSON();
        else if (self.background.isTexture) object.background = self.background.toJSON(m).uuid;
      }
      if (self.environment && self.environment.isTexture && self.environment.isRenderTargetTexture !== true) {
        object.environment = self.environment.toJSON(m).uuid;
      }
    } else if (self.isMesh || self.isLine || self.isPoints) {
      object.geometry = serialize(m.geometries, self.geometry);
      const parameters = self.geometry.parameters;
      if (parameters !== undefined && parameters.shapes !== undefined) {
        const shapes = parameters.shapes;
        if (Array.isArray(shapes)) for (let i = 0, l = shapes.length; i < l; i++) serialize(m.shapes, shapes[i]);
        else serialize(m.shapes, shapes);
      }
    }
    if (self.isSkinnedMesh) {
      object.bindMode = self.bindMode;
      object.bindMatrix = self.bindMatrix.toArray();
      if (self.skeleton !== undefined) {
        serialize(m.skeletons, self.skeleton);
        object.skeleton = self.skeleton.uuid;
      }
    }
    if (self.material !== undefined) {
      if (Array.isArray(self.material)) {
        const uuids = [];
        for (let i = 0, l = self.material.length; i < l; i++) uuids.push(serialize(m.materials, self.material[i]));
        object.material = uuids;
      } else {
        object.material = serialize(m.materials, self.material);
      }
    }
    if (this.children.length > 0) {
      object.children = [];
      for (let i = 0; i < this.children.length; i++) object.children.push(this.children[i]!.toJSON(m).object);
    }
    if (this.animations.length > 0) {
      object.animations = [];
      for (let i = 0; i < this.animations.length; i++) object.animations.push(serialize(m.animations, this.animations[i]));
    }
    if (isRootObject) {
      const geometries = extractFromCache(m.geometries);
      const materials = extractFromCache(m.materials);
      const textures = extractFromCache(m.textures);
      const images = extractFromCache(m.images);
      const shapes = extractFromCache(m.shapes);
      const skeletons = extractFromCache(m.skeletons);
      const animations = extractFromCache(m.animations);
      const nodes = extractFromCache(m.nodes);
      if (geometries.length > 0) output.geometries = geometries;
      if (materials.length > 0) output.materials = materials;
      if (textures.length > 0) output.textures = textures;
      if (images.length > 0) output.images = images;
      if (shapes.length > 0) output.shapes = shapes;
      if (skeletons.length > 0) output.skeletons = skeletons;
      if (animations.length > 0) output.animations = animations;
      if (nodes.length > 0) output.nodes = nodes;
    }
    output.object = object;
    return output;
  }

  clone(recursive?: boolean): this {
    return new (this.constructor as new () => this)().copy(this, recursive);
  }

  copy(source: Object3D, recursive = true): this {
    this.name = source.name;
    this.up.copy(source.up);
    this.position.copy(source.position);
    this.rotation.order = source.rotation.order;
    this.quaternion.copy(source.quaternion);
    this.scale.copy(source.scale);
    this.pivot = source.pivot !== null ? source.pivot.clone() : null;
    this.matrix.copy(source.matrix);
    this.matrixWorld.copy(source.matrixWorld);
    this.matrixAutoUpdate = source.matrixAutoUpdate;
    this.matrixWorldAutoUpdate = source.matrixWorldAutoUpdate;
    this.matrixWorldNeedsUpdate = source.matrixWorldNeedsUpdate;
    this.layers.mask = source.layers.mask;
    this.visible = source.visible;
    this.castShadow = source.castShadow;
    this.receiveShadow = source.receiveShadow;
    this.frustumCulled = source.frustumCulled;
    this.renderOrder = source.renderOrder;
    this.static = source.static;
    this.animations = source.animations.slice();
    this.userData = JSON.parse(JSON.stringify(source.userData));
    if (recursive === true) {
      for (let i = 0; i < source.children.length; i++) this.add(source.children[i]!.clone());
    }
    return this;
  }

  dispose(): void {
    this.dispatchEvent({ type: 'dispose' } as never);
  }
}

function extractFromCache(cache: Record<string, any>): any[] {
  const values = [];
  for (const key in cache) {
    const data = cache[key];
    delete data.metadata;
    values.push(data);
  }
  return values;
}
