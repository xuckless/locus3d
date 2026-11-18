// Deferred world matrices: render() updates a scene's matrices in O(1) on main while the engine computes them for
// drawing; main computes an object's three.js result only when something reads or changes it.
//
// DESIGN
// three's renderer calls scene.updateMatrixWorld() (U) on every render; afterwards every matrix/matrixWorld equals
// U's result, and stays stale until the next update. We must keep exactly that, without walking the scene on main.
//
// * A render stamps the scene root with epoch E (`deferred`, from CLOCK.epoch). Objects under it are *pending* when
//   `resolved < E` and they are *forced* (matrixAutoUpdate on the object or on any ancestor up to the root): for
//   those U's result depends only on the inputs at E (TRS, flags, matrix of matrixAutoUpdate=false objects, the
//   parent's matrixWorld), never on earlier matrix state, so it can be computed later from those inputs.
// * Non-forced objects (matrixAutoUpdate false all the way from the root) form the top region; U is run for them
//   eagerly at render (visiting only `manual` children). Objects with a pivot and objects not yet bound to engine
//   slots are settled eagerly at render as well.
// * settle(o) computes U_E for a pending object (ancestors first) on first access: the matrix/matrixWorld accessors
//   and their `elements`, matrixWorldNeedsUpdate, and every setter of an input other than TRS. Inputs at E:
//     TRS  - live engine memory, unless written since E: then the snapshot of the commit at E (the record's dirty cell
//            says which; a root's transform records are only committed by renders of that root, see dirty.ts);
//     flags, pivot, matrix (auto off) - their setters settle first, so the current value is the value at E;
//     parent matrixWorld - the parent is settled first; if it was changed since E, the copy taken when it was first
//            accessed after E (`copyWorld`, see below) is its value at E.
// * Structure changes (add/remove/attach/clear) settle the moved subtree first and mark it resolved up to now, as
//   does switching matrixAutoUpdate (it changes which descendants are forced).
// * Engine side (core/scene/graph.odin): each commit names its update roots; the engine runs U for forced objects
//   in dirty subtrees only (same compose/multiply operation order, f64, so bit-identical). Everything else main sends:
//   an accessed object is *exposed* (copies of both matrices taken at first access, `copyLocal/copyWorld` = what the
//   engine holds) and the next commit of its root sends each matrix that differs from its copy, except the
//   matrixWorld of forced matrixWorldAutoUpdate objects in a root updated by that commit and the matrix of objects
//   whose local matrix the engine composes itself (matrixAutoUpdate on and no pivot).
//
// Module state: CLOCK (epochs and structure version shared by every object, like three's object id counter) and
// PIVOTS (objects with a pivot). Both are explicit exports.
import { Matrix4 } from '../math/Matrix4.ts';
import { Quaternion } from '../math/Quaternion.ts';
import { Vector3 } from '../math/Vector3.ts';
import { CHUNK_SLOTS } from '../abi/abi.ts';
import { OBJECT_GROUP } from '../runtime/record-kinds.ts';
import type { DirtySet } from '../runtime/dirty.ts';
import type { RecordStore } from '../runtime/records.ts';
import { Matrix_Role } from '../abi/abi.ts';
import type { Object3D } from './Object3D.ts';
import { createObjectMatrix4 } from './ObjectMatrix4.ts';
import { node, rawElements, type NodeState } from './object-state.ts';

export const CLOCK = {
  /** Epoch of the newest deferred update (one per render that defers). */
  epoch: 0,
  /** Bumped by every change of parent links or matrixAutoUpdate; invalidates cached roots. */
  structure: 0,
};

/** Objects whose pivot is set; settled eagerly by renders of their root. */
export const PIVOTS = new Set<Object3D>();

const IDENTITY: readonly number[] = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

/** Root of `o` and whether `o` is forced; cached per structure version (each level reuses its parent's cache). */
export const rootInfo = (o: Object3D): NodeState => {
  const n = node(o);
  if (n.stamp === CLOCK.structure) return n;
  const chain: Object3D[] = [];
  let top: Object3D = o;
  while (top.parent !== null && node(top).stamp !== CLOCK.structure) {
    chain.push(top);
    top = top.parent;
  }
  const t = node(top);
  if (t.stamp !== CLOCK.structure) {
    t.root = top;
    t.forced = t.matrixAutoUpdate;
    t.stamp = CLOCK.structure;
  }
  for (let i = chain.length - 1; i >= 0; i--) {
    const c = node(chain[i]!);
    const p = node(chain[i]!.parent!);
    c.root = p.root;
    c.forced = p.forced || c.matrixAutoUpdate;
    c.stamp = CLOCK.structure;
  }
  return n;
};

export const rootOf = (o: Object3D): Object3D => rootInfo(o).root!;

/** The epoch `o` must be brought up to, or 0 if it is not pending. */
export const pendingEpoch = (o: Object3D): number => {
  const n = rootInfo(o);
  const e = node(n.root!).deferred;
  return e > n.resolved && n.forced ? e : 0;
};

export const ensureMatrix = (o: Object3D): Matrix4 => (node(o).matrix ??= createObjectMatrix4(node(o)));
export const ensureMatrixWorld = (o: Object3D): Matrix4 => (node(o).matrixWorld ??= createObjectMatrix4(node(o)));

const _position = new Vector3();
const _quaternion = new Quaternion();
const _scale = new Vector3();
const _target = new Matrix4();
const _source = new Matrix4();
const _parent = new Matrix4();

/** Transform group `group` of `o` as it was at the root's last deferred update (see DESIGN: TRS). */
const readAtEpoch = (o: Object3D, group: number, out: number[], count: number): void => {
  const b = node(o).binding;
  const v = group === OBJECT_GROUP.position ? o.position : group === OBJECT_GROUP.quaternion ? o.quaternion : o.scale;
  const facade = v as unknown as { _a: ArrayLike<number>; _i: number };
  if (b !== null && b.dirty[group * CHUNK_SLOTS + b.cell] !== 0) {
    const at = b.store.snapshotAddress('object', b.slot, group) / 8;
    for (let k = 0; k < count; k++) out[k] = b.store.real[at + k]!;
    return;
  }
  for (let k = 0; k < count; k++) out[k] = facade._a[facade._i + k]!;
};

const _trs: number[] = [0, 0, 0, 0];

/** The value of `o.matrixWorld` at its root's last deferred update, for a settled `o`. */
const worldAtEpoch = (o: Object3D): ArrayLike<number> => {
  const n = node(o);
  const b = n.binding;
  if (b !== null && b.exposed) return b.copies!.subarray(16, 32);
  return n.matrixWorld === null ? IDENTITY : rawElements(n.matrixWorld);
};

/** three's updateMatrixWorld for one pending forced object at epoch `e` (its ancestors first). */
const computeAt = (o: Object3D, e: number): void => {
  const parent = o.parent;
  if (parent !== null && pendingEpoch(parent) !== 0) computeAt(parent, e);
  const n = node(o);
  const local = rawElements(ensureMatrix(o));
  if (n.matrixAutoUpdate) {
    readAtEpoch(o, OBJECT_GROUP.position, _trs, 3);
    _position.set(_trs[0]!, _trs[1]!, _trs[2]!);
    readAtEpoch(o, OBJECT_GROUP.quaternion, _trs, 4);
    _quaternion.set(_trs[0]!, _trs[1]!, _trs[2]!, _trs[3]!);
    readAtEpoch(o, OBJECT_GROUP.scale, _trs, 3);
    _scale.set(_trs[0]!, _trs[1]!, _trs[2]!);
    _target.elements = local as never;
    _target.compose(_position, _quaternion, _scale);
    applyPivot(local, n.pivot);
  }
  if (n.matrixWorldAutoUpdate === true) {
    const world = rawElements(ensureMatrixWorld(o));
    if (parent === null) {
      for (let k = 0; k < 16; k++) world[k] = local[k]!;
    } else {
      _target.elements = world as never;
      _parent.elements = worldAtEpoch(parent) as never;
      _source.elements = local as never;
      _target.multiplyMatrices(_parent, _source);
    }
  }
  n.matrixWorldNeedsUpdate = false;
  n.resolved = e;
};

/** The pivot term of three's updateMatrix(), applied to composed elements `te`. */
export const applyPivot = (te: number[], pivot: Vector3 | null): void => {
  if (pivot === null) return;
  const px = pivot.x, py = pivot.y, pz = pivot.z;
  te[12]! += px - te[0]! * px - te[4]! * py - te[8]! * pz;
  te[13]! += py - te[1]! * px - te[5]! * py - te[9]! * pz;
  te[14]! += pz - te[2]! * px - te[6]! * py - te[10]! * pz;
};

/** Brings `o` up to its root's last deferred update, if it is pending. */
export const settle = (o: Object3D): void => {
  const e = pendingEpoch(o);
  if (e !== 0) computeAt(o, e);
};

/** Settles every object of `o`'s subtree (parents before children). */
export const settleSubtree = (o: Object3D): void => {
  const stack = [o];
  for (let x = stack.pop(); x !== undefined; x = stack.pop()) {
    settle(x);
    for (let i = x.children.length - 1; i >= 0; i--) stack.push(x.children[i]!);
  }
};

/** Marks `o`'s subtree as reflecting every update so far (after a structure change settled it). */
export const resolveSubtree = (o: Object3D): void => {
  const stack = [o];
  for (let x = stack.pop(); x !== undefined; x = stack.pop()) {
    node(x).resolved = CLOCK.epoch;
    for (const c of x.children) stack.push(c);
  }
};

/** Records that main may change `o`'s matrices: copies what the engine holds and queues `o` for its root's commit. */
export const expose = (o: Object3D): void => {
  const n = node(o);
  const b = n.binding;
  if (b === null || b.exposed) return;
  b.exposed = true;
  const copies = (b.copies ??= new Float64Array(32));
  copies.set(n.matrix === null ? IDENTITY : rawElements(n.matrix), 0);
  copies.set(n.matrixWorld === null ? IDENTITY : rawElements(n.matrixWorld), 16);
  b.set.exposed.add(o);
};

/** The hook behind every matrix access: settle, then expose. */
export const accessMatrices = (o: Object3D): void => {
  settle(o);
  expose(o);
};

/**
 * Render step for a scene root: stamps a new epoch (every forced object becomes pending) and runs three's update for
 * the non-forced top region now. Returns the epoch.
 */
export const deferUpdate = (root: Object3D): number => {
  const e = ++CLOCK.epoch;
  node(root).deferred = e;
  if (!node(root).matrixAutoUpdate) visitRegion(root, false, e);
  return e;
};

/** three's updateMatrixWorld(force) for a non-forced object, recursing into its matrixAutoUpdate=false children. */
const visitRegion = (o: Object3D, force: boolean, e: number): void => {
  const n = node(o);
  n.resolved = e;
  if (n.matrixWorldNeedsUpdate || force) {
    if (n.matrixWorldAutoUpdate === true) {
      if (o.parent === null) o.matrixWorld.copy(o.matrix);
      else o.matrixWorld.multiplyMatrices(o.parent.matrixWorld, o.matrix);
    }
    n.matrixWorldNeedsUpdate = false;
    force = true;
  }
  if (n.manual === null) return;
  for (const c of n.manual) visitRegion(c as Object3D, force, e);
};

const differs = (a: ArrayLike<number>, copies: Float64Array, at: number): boolean => {
  for (let k = 0; k < 16; k++) if (!Object.is(a[k], copies[at + k])) return true;
  return false;
};

/**
 * Appends the matrices main changed for every exposed object of `set` to commit buffer `buffer` (see DESIGN), and
 * clears what was sent. `updatedRoot` is the root this commit updates on the engine, or null.
 */
export const commitExposed = (set: DirtySet, store: RecordStore, buffer: number, bufferAddress: number, updatedRoot: Object3D | null): void => {
  for (const item of set.exposed) {
    const o = item as Object3D;
    const n = node(o);
    const b = n.binding!;
    const copies = b.copies!;
    const local = n.matrix === null ? IDENTITY : rawElements(n.matrix);
    const world = n.matrixWorld === null ? IDENTITY : rawElements(n.matrixWorld);
    let ok = true;
    if ((!n.matrixAutoUpdate || n.pivot !== null) && (b.forceLocal || differs(local, copies, 0))) {
      ok = store.appendMatrix(buffer, bufferAddress, b.slot, b.generation, Matrix_Role.Local, local);
    }
    const info = rootInfo(o);
    const engineComputes = updatedRoot !== null && info.root === updatedRoot && info.forced && n.matrixWorldAutoUpdate === true;
    if (ok && !engineComputes && differs(world, copies, 16)) {
      ok = store.appendMatrix(buffer, bufferAddress, b.slot, b.generation, Matrix_Role.World, world);
    }
    if (!ok) continue; // matrix list full until the engine grows it: stays exposed for the next commit
    b.forceLocal = false;
    b.exposed = false;
    set.exposed.delete(o);
  }
};
