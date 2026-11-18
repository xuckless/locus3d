// Unit tests for the layout math and schema validation.
import { describe, expect, it } from 'vitest';
import { layoutRecord, layoutSchema, validateSchema } from './layout.ts';
import type { EnumDef, RecordDef, Schema } from './types.ts';

const rec = (fields: RecordDef['fields'], name = 'R'): RecordDef => ({ name, doc: 'd', fields });
const f = (name: string, type: string, length?: number | string) =>
  length === undefined ? { name, type, doc: 'd' } : { name, type, length, doc: 'd' };
const ok = (s: Partial<Schema>): Schema => ({ constants: [], aliases: [], enums: [], records: [], ...s });
const lay = (fields: RecordDef['fields'], enums: EnumDef[] = []) => layoutRecord(rec(fields), ok({ enums }));
const scalarAt = (l: ReturnType<typeof lay>, i: number) => {
  const x = l.fields[i];
  if (x?.kind !== 'scalar') throw new Error('expected a scalar field');
  return x;
};

describe('layoutRecord', () => {
  it('packs same-size scalars with no padding', () => {
    const l = lay([f('a', 'u32'), f('b', 'f32')]);
    expect(l.fields.map((x) => x.offset)).toEqual([0, 4]);
    expect([l.size, l.align, l.stride]).toEqual([8, 4, 8]);
  });

  it('pads a small field before a wider one', () => {
    const l = lay([f('a', 'u8'), f('b', 'f64')]);
    expect(l.fields.map((x) => x.offset)).toEqual([0, 8]);
    expect([l.size, l.align]).toEqual([16, 8]);
  });

  it('pads the tail up to the record alignment', () => {
    const l = lay([f('a', 'f64'), f('b', 'u8')]);
    expect(l.fields.map((x) => x.offset)).toEqual([0, 8]);
    expect(l.size).toBe(16);
  });

  it('aligns u16 after u8 and keeps a u8-only record at size 3', () => {
    expect(lay([f('a', 'u8'), f('b', 'u16')]).fields[1]?.offset).toBe(2);
    const bytes = lay([f('a', 'u8'), f('b', 'u8'), f('c', 'u8')]);
    expect([bytes.size, bytes.align]).toEqual([3, 1]);
  });

  it('aligns arrays by element size, not total size', () => {
    const l = lay([f('a', 'u8'), f('m', 'f32', 3), f('d', 'f64', 2)]);
    expect(l.fields.map((x) => x.offset)).toEqual([0, 4, 16]);
    expect(l.fields[1]?.bytes).toBe(12);
    expect(l.size).toBe(32);
  });

  it('reports the natural typed-array index', () => {
    const l = lay([f('a', 'u8'), f('b', 'f64', 3), f('c', 'u16')]);
    expect([0, 1, 2].map((i) => scalarAt(l, i).index)).toEqual([0, 1, 16]);
  });

  it('resolves enum fields to their backing type', () => {
    const e: EnumDef = { name: 'E', doc: 'd', backing: 'u16', members: [{ name: 'A', value: 0 }] };
    const l = lay([f('a', 'u8'), f('e', 'E')], [e]);
    expect(l.fields[1]).toMatchObject({ kind: 'scalar', scalar: 'u16', typeName: 'E', offset: 2 });
  });

  it('rejects unknown types', () => {
    expect(() => lay([f('a', 'nope')])).toThrow(/unknown type/);
  });

  it('resolves aliases and constant-named lengths', () => {
    const s = ok({ constants: [{ name: 'N', value: 3, doc: 'd' }], aliases: [{ name: 'Real', scalar: 'f64', doc: 'd' }] });
    const l = layoutRecord(rec([f('a', 'u8'), f('v', 'Real', 'N')]), s);
    expect(l.fields[1]).toMatchObject({ kind: 'scalar', scalar: 'f64', typeName: 'Real', length: 3, lengthName: 'N', offset: 8, bytes: 24 });
    expect(() => layoutRecord(rec([f('v', 'u8', 'M')]), s)).toThrow(/unknown length constant/);
  });
});

describe('nested records', () => {
  const inner = rec([f('a', 'u8'), f('b', 'f64')], 'Inner');
  const lays = (outer: RecordDef['fields']) => layoutSchema(ok({ records: [inner, rec(outer, 'Outer')] }));

  it('aligns a nested record by its own alignment and sizes it by its stride', () => {
    const [i, o] = lays([f('x', 'u8'), f('inner', 'Inner'), f('y', 'u8')]);
    expect([i?.size, i?.align]).toEqual([16, 8]);
    expect(o?.fields.map((x) => x.offset)).toEqual([0, 8, 24]);
    expect(o?.fields[1]).toMatchObject({ kind: 'record', record: 'Inner', stride: 16, bytes: 16 });
    expect([o?.size, o?.align]).toEqual([32, 8]);
  });

  it('lays out arrays of records', () => {
    const [, o] = lays([f('x', 'u32'), f('many', 'Inner', 3)]);
    expect(o?.fields[1]).toMatchObject({ offset: 8, bytes: 48, length: 3 });
    expect(o?.size).toBe(56);
  });

  it('raises alignment to a declared minimum and pads the size to it', () => {
    const l = layoutRecord({ ...rec([f('a', 'u32')]), align: 64 }, ok({}));
    expect([l.align, l.size, l.declaredAlign]).toEqual([64, 64, 64]);
    expect(() => validateSchema(ok({ records: [{ ...rec([f('a', 'u8')]), align: 24 }] }))).toThrow(/power of two/);
  });

  it('rejects a record used before its declaration', () => {
    expect(() => layoutSchema(ok({ records: [rec([f('inner', 'Inner')], 'Outer'), inner] }))).toThrow(/before its declaration/);
  });
});

describe('validateSchema', () => {
  const e = (members: EnumDef['members'], backing: EnumDef['backing'] = 'u8'): EnumDef => ({
    name: 'E', doc: 'd', backing, members,
  });

  it('rejects duplicate names, fields and values', () => {
    expect(() => validateSchema(ok({ records: [rec([f('a', 'u8'), f('a', 'u8')])] }))).toThrow(/duplicate field/);
    expect(() => validateSchema(ok({ enums: [e([{ name: 'A', value: 0 }, { name: 'A', value: 1 }])] }))).toThrow(
      /duplicate member/,
    );
    expect(() => validateSchema(ok({ enums: [e([{ name: 'A', value: 0 }, { name: 'B', value: 0 }])] }))).toThrow(
      /duplicate value/,
    );
    expect(() => validateSchema(ok({ enums: [e([])], records: [{ ...rec([f('a', 'u8')]), name: 'E' }] }))).toThrow(
      /duplicate constant\/alias\/enum\/record/,
    );
  });

  it('rejects out-of-range enum values and float backings', () => {
    expect(() => validateSchema(ok({ enums: [e([{ name: 'A', value: 256 }])] }))).toThrow(/does not fit u8/);
    expect(() => validateSchema(ok({ enums: [e([{ name: 'A', value: -1 }])] }))).toThrow(/does not fit/);
    expect(() => validateSchema(ok({ enums: [e([], 'f32' as never)] }))).toThrow(/not an integer/);
  });

  it('rejects Odin keywords as names', () => {
    expect(() => validateSchema(ok({ records: [rec([f('matrix', 'f32')])] }))).toThrow(/Odin keyword/);
  });

  it('rejects empty records, bad array lengths and bad constants', () => {
    expect(() => validateSchema(ok({ records: [rec([])] }))).toThrow(/no fields/);
    expect(() => layoutSchema(ok({ records: [rec([f('a', 'u8', 0)])] }))).toThrow(/positive integer/);
    expect(() => layoutSchema(ok({ records: [rec([f('a', 'u8', 1.5)])] }))).toThrow(/positive integer/);
    expect(() => validateSchema(ok({ constants: [{ name: 'C', value: -1, doc: 'd' }] }))).toThrow(/non-negative integer/);
    expect(() => validateSchema(ok({ constants: [{ name: 'C', value: 1, doc: 'd' }], aliases: [{ name: 'C', scalar: 'f32', doc: 'd' }] }))).toThrow(
      /duplicate/,
    );
  });
});

describe('runtime schema', () => {
  it('stores facade-visible transforms as Real and gives every chunk copy the same co-aligned layout', async () => {
    const { schema } = await import('./schema.ts');
    const records = layoutSchema(schema);
    const position = records.find((r) => r.name === 'Object_Position')?.fields[0];
    expect(position).toMatchObject({ kind: 'scalar', typeName: 'Real', offset: 0, length: 3 });
    const chunk = records.find((r) => r.name === 'Object_Chunk');
    expect(chunk?.fields.map((x) => x.name)).toEqual(['live', 'snap', 'render', 'dirty']);
    const groups = records.find((r) => r.name === 'Object_Groups')!;
    expect(groups.size % 64).toBe(0); // live, snap[i] and render start 64-byte co-aligned
  });
});
