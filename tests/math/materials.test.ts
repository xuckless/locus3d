// Differential tests for the material classes (Material and every subclass) vs three@0.187.0: fresh-instance shape, setValues, property writes, clone/copy chains, toJSON/fromJSON, events.
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { LISTENER_METHODS, coverage, differential, firstDiff, KINDS, LOCUS, MAT_PROPS, MATERIAL_CLASSES, materialPropertyNames, REAL, snap } from './diff-harness.ts';
import type { Subject } from './diff-harness.ts';
import { installFakeDom, uninstallFakeDom } from './fake-dom.ts';

beforeAll(installFakeDom);
afterAll(uninstallFakeDom);

type Ctor = new (...args: unknown[]) => Record<string, unknown>;
const lib = (l: typeof REAL, name: string) => (l as unknown as Record<string, Ctor>)[name]!;


/** Every prototype member of three's Material plus a write entry for every property any instance of `cls` carries. */
const materialMethods = (cls: string): Record<string, string> => ({
  setValues: `mparams.${cls}`, toJSON: 'meta', fromJSON: `mjson.${cls} mtexs`, clone: '', copy: `mat.${cls} | matany`, dispose: '',
  onBeforeRender: '', onBeforeCompile: '', customProgramCacheKey: '',
  '=needsUpdate': 'mprim', '=onBeforeCompile': 'fnhook', '=onBeforeRender': 'fnhook',
  ...LISTENER_METHODS,
  ...Object.fromEntries(materialPropertyNames(cls).map((k) => [`=${k}`, `mp.${k}`])),
});

const subject = (cls: string, over: Partial<Subject> = {}): Subject => ({
  name: cls, covers: cls, init: `mat.${cls}`, methods: materialMethods(cls), ids: true,
  // every step snapshots a whole material with its (shared) textures
  iterations: 40, chains: 30, ...over,
});

describe('materials: property table', () => {
  it('has a write entry for every own property and accessor of every material class', () => {
    for (const cls of MATERIAL_CLASSES) {
      for (const k of materialPropertyNames(cls)) expect(MAT_PROPS[k], `${cls}.${k}`).toBeDefined();
      expect(Object.keys(KINDS).includes(`mat.${cls}`)).toBe(true);
    }
  });
});

describe('materials: fresh instances', () => {
  for (const cls of MATERIAL_CLASSES) {
    it(`${cls}: own property names, key order and descriptors equal three's`, () => {
      const real = new (lib(REAL, cls))();
      const mine = new (lib(LOCUS, cls))();
      expect(Object.getOwnPropertyNames(mine)).toEqual(Object.getOwnPropertyNames(real));
      expect(Object.keys(mine)).toEqual(Object.keys(real));
      for (const k of Object.getOwnPropertyNames(real)) {
        const a = Object.getOwnPropertyDescriptor(real, k)!;
        const b = Object.getOwnPropertyDescriptor(mine, k)!;
        expect({ k, enumerable: b.enumerable, writable: b.writable, configurable: b.configurable, accessor: !!b.get }, k)
          .toEqual({ k, enumerable: a.enumerable, writable: a.writable, configurable: a.configurable, accessor: !!a.get });
      }
      expect(firstDiff(snap(mine), snap(real))).toBeUndefined();
      expect(mine.constructor.name).toBe(real.constructor.name);
      expect(mine.type).toBe(real.type);
    });

    it(`${cls}: prototype surface (names, descriptors, arities, statics) equals three's`, () => {
      const T = lib(REAL, cls);
      const L = lib(LOCUS, cls);
      // MeshBasicMaterial carries the renderer's binding hook `_attach`: a locus-only, non-enumerable prototype method.
      const names = (o: object) => Object.getOwnPropertyNames(o).filter((k) => !(cls === 'MeshBasicMaterial' && k === '_attach')).sort();
      expect(names(L.prototype)).toEqual(names(T.prototype));
      expect(Object.getOwnPropertyNames(L).filter((k) => k !== 'prototype').sort()).toEqual(Object.getOwnPropertyNames(T).filter((k) => k !== 'prototype').sort());
      for (const k of names(T.prototype)) {
        const dt = Object.getOwnPropertyDescriptor(T.prototype, k)!;
        const dl = Object.getOwnPropertyDescriptor(L.prototype, k)!;
        expect(typeof dl.value, k).toBe(typeof dt.value);
        expect(!!dl.get, k).toBe(!!dt.get);
        expect(!!dl.set, k).toBe(!!dt.set);
        expect(dl.enumerable, k).toBe(dt.enumerable);
        expect(dl.configurable, k).toBe(dt.configurable);
        if (typeof dt.value === 'function') expect(dl.value.length, `${k}.length`).toBe(dt.value.length);
      }
      expect(L.length, 'constructor.length').toBe(T.length);
      expect(Object.getPrototypeOf(L.prototype) === Object.prototype ? 'Object' : Object.getPrototypeOf(L.prototype).constructor.name)
        .toBe(Object.getPrototypeOf(T.prototype) === Object.prototype ? 'Object' : Object.getPrototypeOf(T.prototype).constructor.name);
    });
  }

  it('the id counter advances by one per material, starts in step with three, and `id` is a read-only own property', () => {
    for (const l of [REAL, LOCUS]) {
      const a = new (lib(l, 'MeshBasicMaterial'))();
      const b = new (lib(l, 'Material'))();
      expect(b.id).toBe((a.id as number) + 1);
      expect(() => { a.id = 5; }).toThrow(TypeError);
    }
    expect(new (lib(LOCUS, 'Material'))().id).toBe(new (lib(REAL, 'Material'))().id);
  });

  it('the default customProgramCacheKey is three\'s source text of the base onBeforeCompile', () => {
    expect((new (lib(LOCUS, 'MeshBasicMaterial'))() as { customProgramCacheKey(): string }).customProgramCacheKey())
      .toBe((new (lib(REAL, 'MeshBasicMaterial'))() as { customProgramCacheKey(): string }).customProgramCacheKey());
  });
});

describe('MeshBasicMaterial engine binding', () => {
  it('lives outside the material (renderers/material-binding.ts): own keys, toJSON and clone match three', () => {
    const P = lib(LOCUS, 'MeshBasicMaterial').prototype;
    expect(Object.getOwnPropertyNames(P)).toEqual(Object.getOwnPropertyNames(lib(REAL, 'MeshBasicMaterial').prototype));
    const m = new (lib(LOCUS, 'MeshBasicMaterial'))({ color: 0x336699 } as never) as Record<string, unknown> & { toJSON(): { uuid: string }; clone(): Record<string, unknown> };
    const theirs = new (lib(REAL, 'MeshBasicMaterial'))({ color: 0x336699 } as never) as Record<string, unknown> & { toJSON(): { uuid: string }; clone(): Record<string, unknown> };
    // one clone per library, so the two id counters stay in step for the differential tests that follow
    const clone = m.clone();
    const theirClone = theirs.clone();
    expect(Object.keys(m)).toEqual(Object.keys(theirs));
    expect(Object.getOwnPropertyNames(m)).toEqual(Object.getOwnPropertyNames(theirs));
    expect(Object.keys(clone)).toEqual(Object.keys(theirClone));
    expect({ ...m.toJSON(), uuid: '' }).toEqual({ ...theirs.toJSON(), uuid: '' });
  });
});

describe('Material differential', () => {
  differential(subject('Material', { iterations: 80, chains: 60 }));
});

for (const cls of MATERIAL_CLASSES.slice(1)) {
  describe(`${cls} differential`, () => {
    differential(subject(cls));
  });
}

describe('every Material prototype member is covered', () => {
  it('Material', () => { coverage('Material', Object.keys(materialMethods('Material')).map((k) => k.replace(/^=/, ''))); });
});
