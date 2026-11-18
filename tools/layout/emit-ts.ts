// Renders the TS module: constants, scalar aliases, const objects per enum, and `as const` offset tables per record.
import { layoutSchema, SCALARS, type FieldLayout, type RecordLayout } from './layout.ts';
import type { AliasDef, ConstantDef, EnumDef, Schema } from './types.ts';

function renderField(f: FieldLayout): string {
  const length = f.length === undefined ? '' : `, length: ${f.length}`;
  const body =
    f.kind === 'record'
      ? `offset: ${f.offset}, bytes: ${f.bytes}, record: '${f.record}', stride: ${f.stride}${length}`
      : `offset: ${f.offset}, index: ${f.index}, bytes: ${f.bytes}, type: '${f.scalar}', array: '${SCALARS[f.scalar].array}'${length}`;
  return `    /** ${f.doc} */\n    ${f.name}: { ${body} },\n`;
}

function renderRecord(r: RecordLayout): string {
  return (
    `/** ${r.doc} Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */\n` +
    `export const ${r.name} = {\n  size: ${r.size},\n  align: ${r.align},\n  stride: ${r.stride},\n  fields: {\n` +
    `${r.fields.map(renderField).join('')}  },\n} as const;\n`
  );
}

const renderConstant = (c: ConstantDef): string => `/** ${c.doc} */\nexport const ${c.name} = ${c.value};\n`;

const renderAlias = (a: AliasDef): string =>
  `/** ${a.doc} */\nexport const ${a.name} = { type: '${a.scalar}', array: '${SCALARS[a.scalar].array}', bytes: ${SCALARS[a.scalar].size} } as const;\n`;

function renderEnum(e: EnumDef): string {
  const members = e.members.map((m) => `  ${m.doc ? `/** ${m.doc} */ ` : ''}${m.name}: ${m.value},\n`).join('');
  return `/** ${e.doc} */\nexport const ${e.name} = {\n${members}} as const;\n`;
}

/** The whole TS module. `header` is the shared generated-file banner. */
export function renderTs(schema: Schema, header: string): string {
  const sections = [
    schema.constants.map(renderConstant).join(''),
    ...schema.aliases.map(renderAlias),
    ...schema.enums.map(renderEnum),
    ...layoutSchema(schema).map(renderRecord),
  ].filter((s) => s !== '');
  return `${header}\n${sections.join('\n')}`;
}
