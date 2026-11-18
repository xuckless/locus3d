// Cold-start cost of the lazy chunk: wasm compile+instantiate time (node/V8) for the naga glue binary.
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { loadNaga } from '../glue/naga-wasm.ts';
const bytes = readFileSync(resolve(import.meta.dirname, '../target/wasm32-unknown-unknown/release/naga_glue.wasm'));
const ts: number[] = [];
for (let i = 0; i < 7; i++) { const t = performance.now(); await loadNaga(bytes); ts.push(performance.now() - t); }
console.log('instantiate ms (first, then median of rest):', ts[0].toFixed(1), ts.slice(1).sort((a, b) => a - b)[3].toFixed(1));
