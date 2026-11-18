// Side effects of three's `updateMatrixWorld` overrides, kept exact across locus3d's deferred world matrices
// (core/world-matrix.ts). three runs each override inside `scene.updateMatrixWorld()`; a deferred render never calls
// it on main, so classes register their override's body here and the renderer (renderers/frame-commit.ts) runs the
// hooks of the root it defers:
//   'before'  before the root's update is deferred and its transforms committed (bodies that write the object's own
//             position/scale/quaternion: Box3Helper, PlaneHelper; those writes are inputs of the update);
//   'after'   after it (bodies that read matrixWorld: Camera.matrixWorldInverse, SkinnedMesh.bindMatrixInverse,
//             SkeletonHelper, AudioListener/PositionalAudio). Reading matrixWorld settles it at the root's newest epoch.
// Hooks with `ordered` (non-idempotent bodies: the audio timer step and param ramps) run in the order three's recursive
// update would (children before parents, siblings in order); the others are independent of each other and run in
// registration order without computing tree paths.
import type { Object3D } from './Object3D.ts';

/** When a hook runs relative to the deferred update of its root. */
export type UpdatePhase = 'before' | 'after';

interface Hook {
  ref: WeakRef<Object3D>;
  phase: UpdatePhase;
  ordered: boolean;
  run: ( object: never ) => unknown;
}

/** Every live registered object; weak, so registering never keeps one alive. Dead entries drop out on the next walk. */
const _hooks: Hook[] = [];

/** Registers `run(object)` to run for `object` whenever a deferred render updates its root, in `phase`. */
export const registerUpdateHook = <T extends Object3D>( object: T, phase: UpdatePhase, run: ( object: T ) => unknown, ordered = false ): void => {

  _hooks.push( { ref: new WeakRef( object ), phase, ordered, run: run as ( object: never ) => unknown } );

};

const rootOf = ( object: Object3D ): Object3D => {

  let root = object;
  while ( root.parent !== null ) root = root.parent;
  return root;

};

/** Child indices from the root down to `object`. */
const pathOf = ( object: Object3D ): number[] => {

  const path: number[] = [];
  for ( let o = object; o.parent !== null; o = o.parent ) path.unshift( o.parent.children.indexOf( o ) );
  return path;

};

/** Order in which a recursive update finishes objects: children before their parent, siblings in order. */
const postOrder = ( a: number[], b: number[] ): number => {

  const n = Math.min( a.length, b.length );
  for ( let i = 0; i < n; i ++ ) if ( a[ i ] !== b[ i ] ) return a[ i ]! - b[ i ]!;
  return b.length - a.length;

};

/** Runs the `phase` hooks of every registered object below `root` (and of `root` itself). */
export const runUpdateHooksUnder = ( root: unknown, phase: UpdatePhase ): void => {

  const ordered: { object: Object3D; path: number[]; run: ( object: never ) => unknown }[] = [];
  let live = 0;
  for ( let i = 0; i < _hooks.length; i ++ ) {

    const hook = _hooks[ i ]!;
    const object = hook.ref.deref();
    if ( object === undefined ) continue;
    _hooks[ live ++ ] = hook;
    if ( hook.phase !== phase || rootOf( object ) !== root ) continue;
    if ( hook.ordered ) ordered.push( { object, path: pathOf( object ), run: hook.run } );
    else hook.run( object as never );

  }

  _hooks.length = live;
  ordered.sort( ( a, b ) => postOrder( a.path, b.path ) );
  for ( const entry of ordered ) entry.run( entry.object as never );

};
