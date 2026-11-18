// Generates js/src/renderers/shaders/{ShaderChunk,ShaderLib}/*.glsl.ts from three.js r187's GLSL modules, with the GLSL strings as the npm build ships them.
// Run: pnpm exec tsx tools/port-glsl.ts  (reads ref/three only; never executes anything from it)

import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const refShaders = join(root, 'ref/three/src/renderers/shaders');
const outShaders = join(root, 'js/src/renderers/shaders');

// Each three module is exactly one of these shapes; anything else is a change upstream that must be ported by hand.
const CHUNK_SOURCE = /^export default \/\* glsl \*\/`[^`]*`;\n?$/;
const LIB_SOURCE = /^export const vertex = \/\* glsl \*\/`[^`]*`;\n\nexport const fragment = \/\* glsl \*\/`[^`]*`;\n?$/;

// three's build transform for GLSL, copied from ref/three/utils/build/rollup.config.js (glsl() plugin).
// It runs over each template literal and replaces it with a JSON string literal, so the npm build's strings are exactly this output.
const GLSL_LITERAL = /\/\* glsl \*\/`(.*?)`/gs;
function buildTransform(p1: string): string {
  return JSON.stringify(
    p1
      .trim()
      .replace(/\r/g, '')
      .replace(/[ \t]*\/\/.*\n/g, '') // remove //
      .replace(/[ \t]*\/\*[\s\S]*?\*\//g, '') // remove /* */
      .replace(/\n{2,}/g, '\n') // # \n+ to \n
  );
}

const dirs = ['ShaderChunk', 'ShaderLib'] as const;
const counts: Record<string, number> = {};

for (const dir of dirs) {
  const srcDir = join(refShaders, dir);
  const outDir = join(outShaders, dir);
  rmSync(outDir, { recursive: true, force: true });
  mkdirSync(outDir, { recursive: true });

  const sources = readdirSync(srcDir).filter((f) => f.endsWith('.glsl.js')).sort();
  for (const file of sources) {
    const name = file.slice(0, -'.glsl.js'.length);
    const relPath = `${dir}/${file}`;
    const source = readFileSync(join(srcDir, file), 'utf8');
    const expected = dir === 'ShaderChunk' ? CHUNK_SOURCE : LIB_SOURCE;
    if (!expected.test(source)) {
      throw new Error(`unexpected module shape in three.js ${relPath}`);
    }
    const body = source.replace(GLSL_LITERAL, (_match, p1: string) => `/* glsl */ ${buildTransform(p1)}`);
    const header =
      `// GLSL shader chunk ${name}: three.js GLSL as shipped in the npm build (comments and blank lines stripped by three's build transform).\n` +
      `// Translated from three.js r187 src/renderers/shaders/${relPath}\n`;
    writeFileSync(join(outDir, `${name}.glsl.ts`), header + body);
  }
  counts[dir] = sources.length;
}

console.log(`generated ${counts.ShaderChunk} chunk files into js/src/renderers/shaders/ShaderChunk/`);
console.log(`generated ${counts.ShaderLib} lib files into js/src/renderers/shaders/ShaderLib/`);
