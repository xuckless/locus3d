// Layout math: validates a schema and computes C-style size, alignment and field offsets (records may nest).
import type { EnumDef, FieldDef, IntScalar, RecordDef, Scalar, Schema } from './types.ts';

/** Per-scalar facts: byte size (= alignment), Odin spelling, natural typed array, value range for enums. */
export const SCALARS = {
  u8: { size: 1, array: 'Uint8Array', min: 0, max: 0xff },
  u16: { size: 2, array: 'Uint16Array', min: 0, max: 0xffff },
  u32: { size: 4, array: 'Uint32Array', min: 0, max: 0xffffffff },
  i32: { size: 4, array: 'Int32Array', min: -0x80000000, max: 0x7fffffff },
  f32: { size: 4, array: 'Float32Array', min: 0, max: 0 },
  f64: { size: 8, array: 'Float64Array', min: 0, max: 0 },
} as const satisfies Record<Scalar, { size: number; array: string; min: number; max: number }>;

/** Odin keywords that cannot name a field or member (the compiler rejects them, but late and cryptically). */
const ODIN_KEYWORDS = [
  'import', 'foreign', 'package', 'typeid', 'when', 'where', 'if', 'else', 'for', 'switch', 'in', 'not_in',
  'do', 'case', 'break', 'continue', 'fallthrough', 'defer', 'return', 'proc', 'struct', 'union', 'enum',
  'bit_set', 'bit_field', 'map', 'dynamic', 'auto_cast', 'cast', 'transmute', 'distinct', 'using', 'context',
  'or_else', 'or_return', 'or_break', 'or_continue', 'asm', 'matrix',
];

const INT_SCALARS: readonly Scalar[] = ['u8', 'u16', 'u32', 'i32'];

interface FieldCommon {
  name: string;
  doc: string;
  /** Element count of a fixed array; undefined for a single value. */
  length?: number;
  /** The schema constant the length was written as, if any (Odin spells the array with it). */
  lengthName?: string;
  offset: number;
  /** Total bytes of the field (element size times length). */
  bytes: number;
}

/** A scalar field; enum and alias fields resolve to their scalar and keep the name they were written with. */
export interface ScalarFieldLayout extends FieldCommon {
  kind: 'scalar';
  scalar: Scalar;
  /** The enum or alias name the field was typed with. */
  typeName?: string;
  /** `offset / BYTES_PER_ELEMENT`: the index into the natural typed array over the record's base. */
  index: number;
}

/** A field holding one record (or a fixed array of them) inline. */
export interface RecordFieldLayout extends FieldCommon {
  kind: 'record';
  record: string;
  /** Byte distance between array elements (the nested record's stride). */
  stride: number;
}

export type FieldLayout = ScalarFieldLayout | RecordFieldLayout;

export interface RecordLayout {
  name: string;
  doc: string;
  align: number;
  /** Set when the schema raised the alignment above the natural one (Odin spells it `#align`). */
  declaredAlign?: number;
  /** C sizeof: end of the last field rounded up to `align`. */
  size: number;
  /** Distance between consecutive pool slots. Always equals `size`; named for pool code. */
  stride: number;
  fields: FieldLayout[];
}

const roundUp = (n: number, to: number): number => Math.ceil(n / to) * to;

function fail(message: string): never {
  throw new Error(`layout schema: ${message}`);
}

function assertUnique(kind: string, names: readonly string[]): void {
  const seen = new Set<string>();
  for (const n of names) {
    if (seen.has(n)) fail(`duplicate ${kind} "${n}"`);
    seen.add(n);
  }
}

/** Throws on anything the generators cannot lay out safely. Type references are checked during layout. */
export function validateSchema(schema: Schema): void {
  const names = [
    ...schema.constants.map((c) => c.name),
    ...schema.aliases.map((a) => a.name),
    ...schema.enums.flatMap((e) => [e.name, ...e.members.map((m) => m.name)]),
    ...schema.records.flatMap((r) => [r.name, ...r.fields.map((f) => f.name)]),
  ];
  for (const n of names) if (ODIN_KEYWORDS.includes(n)) fail(`"${n}" is an Odin keyword`);
  assertUnique(
    'constant/alias/enum/record name',
    [...schema.constants, ...schema.aliases, ...schema.enums, ...schema.records].map((d) => d.name),
  );
  for (const c of schema.constants) {
    if (!Number.isSafeInteger(c.value) || c.value < 0) fail(`constant ${c.name}: ${c.value} is not a non-negative integer`);
  }
  for (const a of schema.aliases) if (!(a.scalar in SCALARS)) fail(`alias ${a.name}: unknown scalar "${a.scalar}"`);
  for (const e of schema.enums) {
    if (!INT_SCALARS.includes(e.backing)) fail(`enum ${e.name}: backing ${e.backing} is not an integer type`);
    assertUnique(`member of ${e.name}`, e.members.map((m) => m.name));
    assertUnique(`value of ${e.name}`, e.members.map((m) => String(m.value)));
    for (const m of e.members) {
      const { min, max } = SCALARS[e.backing];
      if (!Number.isInteger(m.value) || m.value < min || m.value > max) {
        fail(`enum ${e.name}.${m.name}: ${m.value} does not fit ${e.backing}`);
      }
    }
  }
  for (const r of schema.records) {
    if (r.fields.length === 0) fail(`record ${r.name} has no fields`);
    if (r.align !== undefined && (!Number.isInteger(r.align) || r.align < 1 || (r.align & (r.align - 1)) !== 0)) {
      fail(`record ${r.name}: align ${r.align} is not a power of two`);
    }
    assertUnique(`field of ${r.name}`, r.fields.map((f) => f.name));
  }
}

/** Resolves a field's `length` (literal or constant name) to a positive integer. */
function resolveLength(f: FieldDef, schema: Schema, where: string): { length?: number; lengthName?: string } {
  if (f.length === undefined) return {};
  if (typeof f.length === 'string') {
    const c = schema.constants.find((d) => d.name === f.length);
    if (!c) fail(`${where}: unknown length constant "${f.length}"`);
    if (c.value < 1) fail(`${where}: array length must be a positive integer`);
    return { length: c.value, lengthName: c.name };
  }
  if (!Number.isInteger(f.length) || f.length < 1) fail(`${where}: array length must be a positive integer`);
  return { length: f.length };
}

type Resolved =
  | { kind: 'scalar'; scalar: Scalar; typeName?: string }
  | { kind: 'record'; record: RecordLayout };

/** Scalar, alias, enum, or a record already laid out (`earlier`); anything else is an error. */
function resolveType(type: string, schema: Schema, earlier: readonly RecordLayout[], where: string): Resolved {
  if (type in SCALARS) return { kind: 'scalar', scalar: type as Scalar };
  const alias = schema.aliases.find((a) => a.name === type);
  if (alias) return { kind: 'scalar', scalar: alias.scalar, typeName: alias.name };
  const e: EnumDef | undefined = schema.enums.find((d) => d.name === type);
  if (e) return { kind: 'scalar', scalar: e.backing as IntScalar, typeName: e.name };
  const record = earlier.find((r) => r.name === type);
  if (record) return { kind: 'record', record };
  if (schema.records.some((r) => r.name === type)) fail(`${where}: record "${type}" is used before its declaration`);
  fail(`${where}: unknown type "${type}"`);
}

/** Lays out one record with C rules: each field at the next multiple of its alignment. */
export function layoutRecord(record: RecordDef, schema: Schema, earlier: readonly RecordLayout[] = []): RecordLayout {
  let cursor = 0;
  let align = record.align ?? 1;
  const fields: FieldLayout[] = record.fields.map((f) => {
    const where = `${record.name}.${f.name}`;
    const t = resolveType(f.type, schema, earlier, where);
    const len = resolveLength(f, schema, where);
    const elemSize = t.kind === 'scalar' ? SCALARS[t.scalar].size : t.record.stride;
    const elemAlign = t.kind === 'scalar' ? elemSize : t.record.align;
    const offset = roundUp(cursor, elemAlign);
    const bytes = elemSize * (len.length ?? 1);
    cursor = offset + bytes;
    align = Math.max(align, elemAlign);
    const common: FieldCommon = { name: f.name, doc: f.doc, offset, bytes, ...len };
    if (t.kind === 'record') return { ...common, kind: 'record', record: t.record.name, stride: t.record.stride };
    const field: ScalarFieldLayout = { ...common, kind: 'scalar', scalar: t.scalar, index: offset / elemSize };
    if (t.typeName !== undefined) field.typeName = t.typeName;
    return field;
  });
  const size = roundUp(cursor, align);
  const layout: RecordLayout = { name: record.name, doc: record.doc, align, size, stride: size, fields };
  if (record.align !== undefined) layout.declaredAlign = record.align;
  return layout;
}

/** Validates, then lays out every record in schema order. */
export function layoutSchema(schema: Schema): RecordLayout[] {
  validateSchema(schema);
  const out: RecordLayout[] = [];
  for (const r of schema.records) out.push(layoutRecord(r, schema, out));
  return out;
}
