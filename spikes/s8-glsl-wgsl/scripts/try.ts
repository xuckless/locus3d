// Ad-hoc: translate a vertex/fragment file pair and print the result. usage: tsx try.ts <vs.glsl> <fs.glsl> [--glsl]
import { readFileSync } from 'node:fs';
import { loadNaga } from '../glue/naga-wasm.ts';
import { translatePair } from '../glue/translate.ts';
const naga = await loadNaga(readFileSync(new URL('../target/wasm32-unknown-unknown/release/naga_glue.wasm', import.meta.url)));
const [vs, fs] = process.argv.slice(2);
const r = translatePair(naga, readFileSync(vs, 'utf8'), readFileSync(fs, 'utf8'));
console.log(JSON.stringify({ ok: r.ok, errors: r.errors, timings: r.timings }, null, 1));
if (process.argv.includes('--glsl')) console.log(r.debug!.vertex, '\n=====\n', r.debug!.fragment);
if (r.ok && process.argv.includes('--wgsl')) console.log(r.vertex!.wgsl, '\n=====\n', r.fragment!.wgsl);
