// Differential tests for the BufferAttribute family, interleaved buffers and BufferGeometry vs three@0.187.0: every
// prototype member, the accessor-backed fields (`count`, `version`, `index`, `drawRange`, ...) and user code writing
// into or replacing `attribute.array`, compared element by element with Object.is.
import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { differential, firstDiff, LOCUS, REAL, snap, surface } from './diff-harness.ts';
import type { Lib } from './diff-harness.ts';

const VERTEX_ACCESS: Record<string, string> = {
  getComponent: 'bi bc', setComponent: 'bi bc n', getX: 'bi', getY: 'bi', getZ: 'bi', getW: 'bi',
  setX: 'bi n', setY: 'bi n', setZ: 'bi n', setW: 'bi n', setXY: 'bi n n', setXYZ: 'bi n n n', setXYZW: 'bi n n n n',
  applyMatrix4: 'm4', applyNormalMatrix: 'm3', transformDirection: 'm4', _denormalize: 'n', _normalize: 'n',
};

/** User code around an attribute: writing into its array, replacing it, flagging it (what renderers react to). */
const ARRAY_USE: Record<string, string> = {
  'array.fill': 'n', 'array.set': 'nums', 'array.reverse': '', '=array': 'tarr2', '=count': 'bi', '=version': 'n',
  '=needsUpdate': 'bool', addEventListener: 'etype listener', dispatchEvent: 'evt',
};

const BUFFER_ATTRIBUTE_METHODS: Record<string, string> = {
  ...VERTEX_ACCESS, ...ARRAY_USE,
  onUploadCallback: '', setUsage: 'usage', addUpdateRange: 'bi bi', clearUpdateRanges: '', copy: 'ba', copyAt: 'bi ba bi', copyArray: 'nums',
  applyMatrix3: 'm3', set: 'nums | nums bi', onUpload: 'upfn', clone: '', toJSON: '', dispose: '',
};

describe('BufferAttribute differential', () => {
  surface('BufferAttribute', false); // `new BufferAttribute()` has no array: its JSON throws in three too
  differential({ name: 'BufferAttribute', covers: 'BufferAttribute', init: 'ba', methods: BUFFER_ATTRIBUTE_METHODS, iterations: 150, chains: 80 });
});

for (const cls of ['Int8BufferAttribute', 'Uint8BufferAttribute', 'Uint8ClampedBufferAttribute', 'Int16BufferAttribute', 'Uint16BufferAttribute', 'Int32BufferAttribute', 'Uint32BufferAttribute', 'Float16BufferAttribute', 'Float32BufferAttribute']) {
  describe(`${cls} differential`, () => {
    surface(cls, false);
    differential({
      name: cls, covers: cls, init: `va.${cls}`, iterations: 40, chains: 20,
      methods: { ...VERTEX_ACCESS, setXY: 'bi n n', copy: 'ba', clone: '', toJSON: '', '=needsUpdate': 'bool', '=array': 'tarr2' },
    });
  });
}

describe('InstancedBufferAttribute differential', () => {
  surface('InstancedBufferAttribute', false);
  differential({
    name: 'InstancedBufferAttribute', covers: 'InstancedBufferAttribute', init: 'iba', iterations: 60, chains: 30,
    methods: { ...BUFFER_ATTRIBUTE_METHODS, copy: 'iba | ba', '=meshPerAttribute': 'bi' },
  });
});

const INTERLEAVED_BUFFER_METHODS: Record<string, string> = {
  onUploadCallback: '', '=needsUpdate': 'bool', setUsage: 'usage', addUpdateRange: 'bi bi', clearUpdateRanges: '', copy: 'ib',
  copyAt: 'bi ib bi', set: 'nums | nums bi', clone: 'ibdata', onUpload: 'upfn', toJSON: 'ibdata',
  'array.fill': 'n', '=array': 'tarr2', '=count': 'bi', '=version': 'n', '=stride': 'bi',
};

describe('InterleavedBuffer differential', () => {
  surface('InterleavedBuffer', false); // instance JSON embeds a random uuid
  differential({ name: 'InterleavedBuffer', covers: 'InterleavedBuffer', init: 'ib', methods: INTERLEAVED_BUFFER_METHODS, iterations: 150, chains: 80 });
});

describe('InstancedInterleavedBuffer differential', () => {
  surface('InstancedInterleavedBuffer', false);
  differential({
    name: 'InstancedInterleavedBuffer', covers: 'InstancedInterleavedBuffer', init: 'iib', iterations: 60, chains: 30,
    methods: { ...INTERLEAVED_BUFFER_METHODS, copy: 'iib | ib' },
  });
});

describe('InterleavedBufferAttribute differential', () => {
  surface('InterleavedBufferAttribute', false);
  differential({
    name: 'InterleavedBufferAttribute', covers: 'InterleavedBufferAttribute', init: 'ibattr', iterations: 150, chains: 80,
    methods: {
      ...VERTEX_ACCESS, '=needsUpdate': 'bool', clone: ' | ibdata', toJSON: ' | ibdata', 'data.array.fill': 'n', '=offset': 'bi', '=itemSize': 'bi',
    },
    // `count` and `array` are getters of the prototype (no setter, as in three); read through every snapshot.
    covered: { count: 'getter, in every snapshot', array: 'getter, in every snapshot' },
  });
});

describe('GLBufferAttribute differential', () => {
  surface('GLBufferAttribute', false);
  differential({
    name: 'GLBufferAttribute', covers: 'GLBufferAttribute', init: 'glba', iterations: 60, chains: 30,
    methods: { '=needsUpdate': 'bool', setBuffer: 'ibdata', setType: 'n bi', setItemSize: 'bi', setCount: 'bi' },
  });
});

const GEOMETRY_METHODS: Record<string, string> = {
  getIndex: '', setIndex: 'idxarg', setIndirect: 'indirect | indirect gint', getIndirect: '', getAttribute: 'aname', setAttribute: 'aname ba',
  deleteAttribute: 'aname', hasAttribute: 'aname', addGroup: 'gint gint | gint gint gint', clearGroups: '', setDrawRange: 'gint gint',
  applyMatrix4: 'm4', applyQuaternion: 'q', rotateX: 'ang', rotateY: 'ang', rotateZ: 'ang', translate: 'n n n', scale: 'n n n', lookAt: 'v3',
  center: '', setFromPoints: 'v3a | v2a', computeBoundingBox: '', computeBoundingSphere: '', computeTangents: '', computeVertexNormals: '',
  normalizeNormals: '', toNonIndexed: '', toJSON: '', clone: '', copy: 'geo', dispose: '',
  'drawRange.count': '', '=index': 'ba', 'attributes.position.setX': 'bi n', addEventListener: 'etype listener',
};

describe('BufferGeometry differential', () => {
  surface('BufferGeometry', false); // instance JSON embeds a random uuid
  differential({ name: 'BufferGeometry', covers: 'BufferGeometry', init: 'geo', methods: GEOMETRY_METHODS, iterations: 120, chains: 60 });
});

describe('InstancedBufferGeometry differential', () => {
  surface('InstancedBufferGeometry', false);
  differential({
    name: 'InstancedBufferGeometry', covers: 'InstancedBufferGeometry', init: 'igeo', iterations: 60, chains: 30,
    methods: { ...GEOMETRY_METHODS, copy: 'igeo | geo', '=instanceCount': 'gint' },
  });
});

/** Own enumerable keys, in order, of a freshly constructed instance of `name` with `args` (lib-built). */
const keysOf = (lib: Lib, name: string, args: (lib: Lib) => unknown[]) => Object.keys(new (lib[name as keyof Lib] as new (...a: unknown[]) => object)(...args(lib)));

describe('buffer classes construct three-shaped instances', () => {
  const cases: [string, (lib: Lib) => unknown[]][] = [
    ['BufferAttribute', () => [new Float32Array(6), 3]],
    ['Float16BufferAttribute', () => [[1, 2], 2]],
    ['InstancedBufferAttribute', () => [new Float32Array(4), 2, true, 3]],
    ['InterleavedBuffer', () => [new Float32Array(6), 3]],
    ['InstancedInterleavedBuffer', () => [new Float32Array(6), 3, 2]],
    ['InterleavedBufferAttribute', (l) => [new l.InterleavedBuffer(new Float32Array(6), 3), 3, 0]],
    ['GLBufferAttribute', () => [{}, 5126, 3, 4, 2]],
    ['BufferGeometry', () => []],
    ['InstancedBufferGeometry', () => []],
  ];
  for (const [name, args] of cases) {
    it(`${name}: own key order, enumerability and values equal three's`, () => {
      expect(keysOf(LOCUS, name, args)).toEqual(keysOf(REAL, name, args));
      const mine = new (LOCUS[name as keyof Lib] as new (...a: unknown[]) => Record<string, unknown>)(...args(LOCUS));
      const theirs = new (REAL[name as keyof Lib] as new (...a: unknown[]) => Record<string, unknown>)(...args(REAL));
      for (const k of Object.keys(theirs)) expect(Object.getOwnPropertyDescriptor(mine, k)!.enumerable, k).toBe(true);
      // snap: own enumerable values in key order, uuids skipped (JSON.stringify would call these classes' toJSON(key))
      expect(firstDiff(snap(mine), snap(theirs))).toBeUndefined();
    });
  }

  it('attribute.array keeps the identity of the array the user passed', () => {
    const array = new Float32Array([1, 2, 3, 4, 5, 6]);
    const attribute = new LOCUS.BufferAttribute(array, 3) as unknown as THREE.BufferAttribute;
    expect(attribute.array).toBe(array);
    const geometry = new LOCUS.BufferGeometry() as unknown as THREE.BufferGeometry;
    geometry.setAttribute('position', attribute);
    expect(geometry.getAttribute('position').array).toBe(array);
    const replacement = new Float32Array(9);
    attribute.array = replacement;
    expect(attribute.array).toBe(replacement);
  });
});

describe('Mesh.toJSON serializes its geometry as three does', () => {
  type Ctors = Record<'BufferGeometry' | 'Float32BufferAttribute' | 'InterleavedBuffer' | 'InterleavedBufferAttribute' | 'MeshBasicMaterial' | 'Mesh', new (...a: unknown[]) => any>;
  const build = (lib: Ctors) => {
    const geometry = new lib.BufferGeometry();
    geometry.uuid = 'g';
    geometry.setAttribute('position', new lib.Float32BufferAttribute([0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0], 3));
    const interleaved = new lib.InterleavedBuffer(new Float32Array([0, 1, 0, 1, 1, 1, 0, 0]), 2);
    interleaved.uuid = 'ib';
    (interleaved.array.buffer as { _uuid?: string })._uuid = 'ab';
    geometry.setAttribute('uv', new lib.InterleavedBufferAttribute(interleaved, 2, 0));
    geometry.setIndex([0, 1, 2, 2, 1, 3]);
    geometry.addGroup(0, 3, 0);
    geometry.addGroup(3, 3, 1);
    geometry.computeBoundingSphere();
    const material = new lib.MeshBasicMaterial({ color: 0x336699 });
    material.uuid = 'm';
    const mesh = new lib.Mesh(geometry, [material, material]);
    mesh.uuid = 'o';
    return mesh.toJSON();
  };
  it('equal JSON for an indexed, grouped, interleaved geometry', async () => {
    const locus = await import('../../js/src/index.ts');
    expect(JSON.parse(JSON.stringify(build(locus as never)))).toEqual(JSON.parse(JSON.stringify(build(THREE as never))));
  });
});
