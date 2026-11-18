// Renders the Odin package: constants, scalar aliases, enums, structs in natural layout, and #asserts pinning every offset.
import { layoutSchema, type FieldLayout, type RecordLayout } from './layout.ts';
import type { AliasDef, ConstantDef, EnumDef, Schema } from './types.ts';

const odinType = (f: FieldLayout): string => {
  const base = f.kind === 'record' ? f.record : (f.typeName ?? f.scalar);
  return f.length === undefined ? base : `[${f.lengthName ?? f.length}]${base}`;
};

const comment = (doc: string, indent = ''): string => `${indent}// ${doc}\n`;

const renderConstant = (c: ConstantDef): string => `${comment(c.doc)}${c.name} :: ${c.value}\n`;

const renderAlias = (a: AliasDef): string => `${comment(a.doc)}${a.name} :: ${a.scalar}\n`;

function renderEnum(e: EnumDef): string {
  const members = e.members
    .map((m) => `${m.doc ? comment(m.doc, '\t') : ''}\t${m.name} = ${m.value},\n`)
    .join('');
  return `${comment(e.doc)}${e.name} :: enum ${e.backing} {\n${members}}\n`;
}

function renderRecord(r: RecordLayout): string {
  const fields = r.fields.map((f) => `${comment(f.doc, '\t')}\t${f.name}: ${odinType(f)},\n`).join('');
  const consts =
    `${r.name}_SIZE :: ${r.size}\n${r.name}_ALIGN :: ${r.align}\n${r.name}_STRIDE :: ${r.stride}\n`;
  const asserts =
    `#assert(size_of(${r.name}) == ${r.name}_SIZE)\n#assert(align_of(${r.name}) == ${r.name}_ALIGN)\n` +
    r.fields.map((f) => `#assert(offset_of(${r.name}, ${f.name}) == ${f.offset})\n`).join('');
  const align = r.declaredAlign === undefined ? '' : ` #align (${r.declaredAlign})`;
  return `${comment(r.doc)}${r.name} :: struct${align} {\n${fields}}\n\n${consts}\n${asserts}`;
}

/** The whole `abi` package file. `header` is the shared generated-file banner. */
export function renderOdin(schema: Schema, header: string): string {
  const sections = [
    schema.constants.map(renderConstant).join(''),
    ...schema.aliases.map(renderAlias),
    ...schema.enums.map(renderEnum),
    ...layoutSchema(schema).map(renderRecord),
  ].filter((s) => s !== '');
  return `${header}package abi\n\n${sections.join('\n')}`;
}
