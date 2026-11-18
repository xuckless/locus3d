// Compares diagnostics for invalid user GLSL: naga path (glue + naga) vs glslang-wasm check() on the original ES 300 source.
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { loadNaga } from '../glue/naga-wasm.ts';
import { translatePair } from '../glue/translate.ts';

const here = resolve(import.meta.dirname, '..');
const naga = await loadNaga(readFileSync(resolve(here, 'target/wasm32-unknown-unknown/release/naga_glue.wasm')));
const { createGlslang } = await import(pathToFileURL(resolve(here, 'work/npm/glslang-wasm/package/dist/index.js')).href);
const glslang = await createGlslang();
const stub = readFileSync(resolve(here, 'corpus/stub.vert.glsl'), 'utf8');
const rows: any[] = [];
for (const f of ['syntax_error_line5', 'type_error_only_line6', 'type_error_line6']) {
  const src = readFileSync(resolve(here, `corpus/invalid/${f}.frag.glsl`).replace('type_error_only_line6.frag', 'type_error_only_line6.frag'), 'utf8');
  const n = translatePair(naga, stub, src);
  const g = await glslang.check(src, { stage: 'fragment' });
  rows.push({ file: f, naga: n.errors, glslang: g.diagnostics });
  console.log('==', f, '\n naga   :', JSON.stringify(n.errors), '\n glslang:', JSON.stringify(g.diagnostics));
}
writeFileSync(resolve(here, 'out/error-quality.json'), JSON.stringify(rows, null, 1));
