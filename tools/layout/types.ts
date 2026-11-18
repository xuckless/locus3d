// Schema vocabulary: the declarative shapes that schema.ts is written in and the generators consume.

/** Integer scalars (valid enum backings). */
export type IntScalar = 'u8' | 'u16' | 'u32' | 'i32';
/** Every scalar a field may use. */
export type Scalar = IntScalar | 'f32' | 'f64';

/** A named integer, emitted as an Odin constant and a TS const; array lengths may name one. */
export interface ConstantDef {
  name: string;
  value: number;
  doc: string;
}

/** A named scalar (e.g. `Real`): fields typed by it switch together when the alias changes. */
export interface AliasDef {
  name: string;
  scalar: Scalar;
  doc: string;
}

export interface EnumMember {
  name: string;
  /** Explicit: values are ABI and never implied by position. */
  value: number;
  doc?: string;
}

export interface EnumDef {
  name: string;
  doc: string;
  backing: IntScalar;
  members: readonly EnumMember[];
}

export interface FieldDef {
  name: string;
  /** A scalar, or the name of a schema alias, enum, or record declared earlier. */
  type: Scalar | (string & {});
  /** Present for fixed arrays: a positive integer or the name of a schema constant. */
  length?: number | string;
  doc: string;
}

/** One array-of-structs pool record. Field order is memory order. */
export interface RecordDef {
  name: string;
  doc: string;
  /** Minimum alignment in bytes (a power of two), raising the natural one; e.g. so bulk copies stay co-aligned. */
  align?: number;
  fields: readonly FieldDef[];
}

export interface Schema {
  constants: readonly ConstantDef[];
  aliases: readonly AliasDef[];
  enums: readonly EnumDef[];
  /** In dependency order: a record may only contain records declared before it. */
  records: readonly RecordDef[];
}
