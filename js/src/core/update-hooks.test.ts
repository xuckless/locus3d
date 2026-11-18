// Unit tests of the deferred-render update hooks (update-hooks.ts): SkinnedMesh's bindMatrixInverse body.
import { expect, it } from 'vitest';
import { Group } from '../objects/Group.ts';
import { SkinnedMesh } from '../objects/SkinnedMesh.ts';
import { runUpdateHooksUnder } from './update-hooks.ts';

it('the after hooks set bindMatrixInverse as three\'s updateMatrixWorld does, per bind mode, only below the root', () => {
  const root = new Group();
  const other = new Group();
  const attached = new SkinnedMesh();
  const detached = new SkinnedMesh();
  const elsewhere = new SkinnedMesh();
  root.add(attached, detached);
  other.add(elsewhere);
  attached.position.set(1, 2, 3);
  detached.position.set(4, 5, 6);
  detached.bindMode = 'detached';
  detached.bindMatrix.makeTranslation(7, 8, 9);
  elsewhere.position.set(1, 1, 1);
  root.updateMatrixWorld(true);
  attached.bindMatrixInverse.identity();
  detached.bindMatrixInverse.identity();
  elsewhere.bindMatrixInverse.identity();
  runUpdateHooksUnder(root, 'before');
  expect(attached.bindMatrixInverse.equals(attached.matrixWorld.clone().identity())).toBe(true); // not a before hook
  runUpdateHooksUnder(root, 'after');
  expect(attached.bindMatrixInverse.equals(attached.matrixWorld.clone().invert())).toBe(true);
  expect(detached.bindMatrixInverse.equals(detached.bindMatrix.clone().invert())).toBe(true);
  expect(elsewhere.bindMatrixInverse.equals(elsewhere.matrixWorld.clone().identity())).toBe(true);
});
