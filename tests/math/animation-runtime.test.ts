// Differential tests for the animation runtime (PropertyBinding, PropertyMixer, AnimationObjectGroup, AnimationAction, AnimationMixer) vs three@0.187.0:
// random trees (Object3D/Group/Scene roots, meshes with morph targets and materials, skinned meshes, nested and uuid names), random clips and operation
// sequences; after every operation every animated property of every node, the caches, counters, events, console output and results are compared with Object.is.
import { describe, expect, it } from 'vitest';
import { LOCUS, REAL, Rng, coverage, surface } from './diff-harness.ts';
import { OP_NAMES, genRecipe, playRecipe } from './anim-fixtures.ts';

const names = (t: keyof typeof OP_NAMES): string[] => OP_NAMES[t].map((n) => n.replace(/^=/, ''));
const DATA = (why: string, ...keys: string[]) => Object.fromEntries(keys.map((k) => [k, why]));

describe('animation runtime surfaces', () => {
  for (const name of ['PropertyMixer', 'AnimationObjectGroup', 'AnimationAction', 'AnimationMixer']) surface(name, false);
});

describe('PropertyBinding surface', () => {
  // `surface` compares data members by identity; PropertyBinding's prototype holds tables (compared by value here, with the function members of the getter/setter tables by name).
  it('property names, descriptors, arities, tables and statics equal three\'s', () => {
    const T = REAL.PropertyBinding as unknown as { prototype: Record<string, unknown>; length: number };
    const L = LOCUS.PropertyBinding as unknown as typeof T;
    const keys = (o: object) => Object.getOwnPropertyNames(o).sort();
    expect(keys(L.prototype)).toEqual(keys(T.prototype));
    expect(keys(L).filter((k) => k !== 'prototype')).toEqual(keys(T).filter((k) => k !== 'prototype'));
    for (const k of keys(T.prototype)) {
      const dt = Object.getOwnPropertyDescriptor(T.prototype, k)!;
      const dl = Object.getOwnPropertyDescriptor(L.prototype, k)!;
      expect(typeof dl.value, k).toBe(typeof dt.value);
      expect(dl.enumerable, k).toBe(dt.enumerable);
      if (typeof dt.value === 'function') expect(dl.value.length, k).toBe(dt.value.length);
      else {
        const fnNames = (v: unknown): unknown => (Array.isArray(v) ? v.map(fnNames) : typeof v === 'function' ? v.name : v);
        expect(fnNames(dl.value), k).toEqual(fnNames(dt.value));
      }
    }
    expect(L.length).toBe(T.length);
  });
});

describe('animation runtime covers every three prototype member', () => {
  it('PropertyBinding', () => coverage('PropertyBinding', names('b'), DATA('tables compared by the surface test and through bind', 'BindingType', 'Versioning', 'GetterByBindingType', 'SetterByBindingTypeAndVersioning')));
  it('PropertyMixer', () => coverage('PropertyMixer', names('p')));
  it('AnimationObjectGroup', () => coverage('AnimationObjectGroup', names('g')));
  it('AnimationAction', () => coverage('AnimationAction', names('a')));
  it('AnimationMixer', () => coverage('AnimationMixer', names('m')));
});

const play = (label: string, seeds: number, options: (seed: number) => Parameters<typeof genRecipe>[1]) => {
  it(label, () => {
    for (let seed = 1; seed <= seeds; seed++) {
      const recipe = genRecipe(new Rng(seed * 7919), options(seed));
      expect(playRecipe(recipe, seed), `seed ${seed}`).toBeUndefined();
    }
  });
};

describe('animation runtime differential', () => {
  play('mixer on a detached or scene root: 150 random operation sequences match three bit-for-bit', 150, () => ({}));
  play('mixer on an AnimationObjectGroup (Composite bindings): 60 sequences match', 60, () => ({ group: true }));
  play('objects bound to engine memory with deferred world matrices: 40 sequences match, writes land', 40, () => ({ bound: true }));
});
