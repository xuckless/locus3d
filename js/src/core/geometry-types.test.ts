// Type-level test (checked by `pnpm typecheck`): the buffer attribute and geometry classes and @types/three's
// declarations are mutually assignable, except the gaps pinned below with their reason.
import { expect, it } from 'vitest';
import * as THREE from 'three';
import {
  BufferAttribute, Float16BufferAttribute, Float32BufferAttribute, Int16BufferAttribute, Int32BufferAttribute, Int8BufferAttribute,
  Uint16BufferAttribute, Uint32BufferAttribute, Uint8BufferAttribute, Uint8ClampedBufferAttribute,
} from './BufferAttribute.ts';
import { BufferGeometry } from './BufferGeometry.ts';
import type { NormalBufferAttributes } from './BufferGeometry.ts';
import { GLBufferAttribute } from './GLBufferAttribute.ts';
import { InstancedBufferAttribute } from './InstancedBufferAttribute.ts';
import { InstancedBufferGeometry } from './InstancedBufferGeometry.ts';
import { InstancedInterleavedBuffer } from './InstancedInterleavedBuffer.ts';
import { InterleavedBuffer } from './InterleavedBuffer.ts';
import { InterleavedBufferAttribute } from './InterleavedBufferAttribute.ts';

it('BufferAttribute and its typed variants <-> THREE', () => {
  const a: THREE.BufferAttribute = new BufferAttribute(new Float32Array(3), 3);
  // @types/three omits `_normalizationScale`, `_normalize` and `_denormalize` (present in three's JS).
  // @ts-expect-error reverse direction: those members are missing from @types/three's BufferAttribute
  const b: BufferAttribute = new THREE.BufferAttribute(new Float32Array(3), 3);
  const variants: THREE.BufferAttribute[] = [
    new Int8BufferAttribute([1], 1), new Uint8BufferAttribute([1], 1), new Uint8ClampedBufferAttribute([1], 1), new Int16BufferAttribute([1], 1),
    new Uint16BufferAttribute([1], 1), new Int32BufferAttribute([1], 1), new Uint32BufferAttribute([1], 1), new Float16BufferAttribute([1], 1),
    new Float32BufferAttribute([1], 1),
  ];
  const c: THREE.Float16BufferAttribute = new Float16BufferAttribute([1, 2], 2);
  const d: THREE.InstancedBufferAttribute = new InstancedBufferAttribute(new Float32Array(2), 2, false, 2);
  expect([a, b, c, d, ...variants]).toHaveLength(13);
});

it('InterleavedBuffer, InstancedInterleavedBuffer, InterleavedBufferAttribute <-> THREE', () => {
  const ib = new InterleavedBuffer(new Float32Array(6), 3);
  const a: THREE.InterleavedBuffer = ib;
  const b: InterleavedBuffer = new THREE.InterleavedBuffer(new Float32Array(6), 3);
  const c: THREE.InstancedInterleavedBuffer = new InstancedInterleavedBuffer(new Float32Array(6), 3, 2);
  const d: THREE.InterleavedBufferAttribute = new InterleavedBufferAttribute(ib, 3, 0);
  // @types/three omits `_normalizationScale`, `_normalize` and `_denormalize`; see above.
  // @ts-expect-error reverse direction
  const e: InterleavedBufferAttribute = new THREE.InterleavedBufferAttribute(new THREE.InterleavedBuffer(new Float32Array(6), 3), 3, 0);
  expect([a, b, c, d, e]).toHaveLength(5);
});

it('GLBufferAttribute <-> THREE', () => {
  const buffer = {} as WebGLBuffer;
  const a: THREE.GLBufferAttribute = new GLBufferAttribute(buffer, 5126, 3, 4, 2);
  const b: GLBufferAttribute = new THREE.GLBufferAttribute(buffer, 5126, 3, 4, 2);
  expect([a, b]).toHaveLength(2);
});

it('BufferGeometry, InstancedBufferGeometry <-> THREE', () => {
  // Pinned: written as `const a: THREE.BufferGeometry = new BufferGeometry()`, TS infers the attribute map from the
  // annotation, which fails our constraint (see the reverse direction below) and falls back to NormalOrGLBufferAttributes.
  const a: THREE.BufferGeometry = new BufferGeometry<NormalBufferAttributes>();
  const inferred = new BufferGeometry();
  const a2: THREE.BufferGeometry = inferred;
  // Pinned: @types/three's attribute classes lack the private members above, so its geometries are not assignable to ours.
  // @ts-expect-error reverse direction
  const b: BufferGeometry = new THREE.BufferGeometry();
  const c: THREE.InstancedBufferGeometry = new InstancedBufferGeometry();
  const geometry = new BufferGeometry().setAttribute('position', new Float32BufferAttribute([0, 0, 0], 3)).setIndex([0]);
  const position: THREE.BufferAttribute | THREE.InterleavedBufferAttribute = geometry.getAttribute('position');
  const json: THREE.BufferGeometryJSON = geometry.toJSON();
  expect([a, a2, b, c, position, json]).toHaveLength(6);
});
