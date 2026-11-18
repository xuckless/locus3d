// Parity of ShaderChunk, ShaderLib and UniformsLib with the real three@0.187.0 package: keys, key order, GLSL strings and uniforms.
import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { ShaderChunk, ShaderLib, UniformsLib } from '../../js/src/index.ts';

type Dict = Record<string, unknown>;
interface Program { uniforms: Dict; vertexShader: string; fragmentShader: string }

// Plain data stays as it is; a class instance (Color, Vector2, Matrix3, ...) becomes its constructor name plus its own fields.
function snapshot(value: unknown): unknown {
  if (value === null || typeof value !== 'object') return value;
  if (Array.isArray(value)) return value.map(snapshot);
  const fields: Dict = {};
  for (const key of Object.keys(value)) fields[key] = snapshot((value as Dict)[key]);
  const proto = Object.getPrototypeOf(value);
  return proto === Object.prototype || proto === null ? fields : { type: proto.constructor.name, ...fields };
}

function expectSameUniforms(ours: Dict, theirs: Dict): void {
  expect(Object.keys(ours)).toEqual(Object.keys(theirs));
  for (const key of Object.keys(theirs)) {
    expect(JSON.stringify(snapshot(ours[key]))).toBe(JSON.stringify(snapshot(theirs[key])));
  }
}

describe('ShaderChunk', () => {
  const ours = ShaderChunk as unknown as Dict;
  const theirs = THREE.ShaderChunk as unknown as Dict;

  it('has the same keys in the same order', () => {
    expect(Object.keys(ours)).toEqual(Object.keys(theirs));
  });

  it('has identical GLSL strings', () => {
    const mismatched = Object.keys(theirs).filter((key) => ours[key] !== theirs[key]);
    expect(mismatched).toEqual([]);
  });
});

describe('ShaderLib', () => {
  const ours = ShaderLib as unknown as Record<string, Program>;
  const theirs = THREE.ShaderLib as unknown as Record<string, Program>;

  it('has the same program names in the same order', () => {
    expect(Object.keys(ours)).toEqual(Object.keys(theirs));
  });

  it.each(Object.keys(THREE.ShaderLib))('%s matches three.js', (name) => {
    const program = ours[name];
    expect(program).toBeDefined();
    expect(Object.keys(program!)).toEqual(Object.keys(theirs[name]!));
    expect(program!.vertexShader).toBe(theirs[name]!.vertexShader);
    expect(program!.fragmentShader).toBe(theirs[name]!.fragmentShader);
    expectSameUniforms(program!.uniforms, theirs[name]!.uniforms);
  });
});

describe('UniformsLib', () => {
  const ours = UniformsLib as unknown as Dict;
  const theirs = THREE.UniformsLib as unknown as Dict;

  it('has the same groups in the same order', () => {
    expect(Object.keys(ours)).toEqual(Object.keys(theirs));
  });

  it.each(Object.keys(THREE.UniformsLib))('%s matches three.js', (group) => {
    expectSameUniforms(ours[group] as Dict, theirs[group] as Dict);
  });
});
