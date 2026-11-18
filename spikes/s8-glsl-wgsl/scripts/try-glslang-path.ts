// Candidate B: glslang-wasm (GLSL ES 300 -> SPIR-V, as shipped on npm) then naga-wasm (SPIR-V -> WGSL), no glue at all.
// Shows what the two-step path accepts on raw three GLSL. Output: out/glslang-naga/results.json
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const here = resolve(import.meta.dirname, '..');
const npm = resolve(here, 'work/npm');
const { createGlslang } = await import(pathToFileURL(resolve(npm, 'glslang-wasm/package/dist/index.js')).href);
const naga: any = await import(pathToFileURL(resolve(npm, 'naga-wasm/package/dist/index.js')).href);
await naga.init({ module_or_path: readFileSync(resolve(npm, 'naga-wasm/package/dist/wasm/naga_bg.wasm')) });
const glslang = await createGlslang();
const manifest: any[] = JSON.parse(readFileSync(resolve(here, 'corpus/manifest.json'), 'utf8'));
const out: any[] = [];
const modes = [
  { name: 'opengl+autoMap', o: { client: 'opengl', autoMap: true } },
  { name: 'vulkan+autoMap', o: { client: 'vulkan', autoMap: true } },
];
for (const c of manifest) {
  const row: any = { id: c.id, group: c.group, modes: {} };
  for (const m of modes) {
    const r: any = {};
    for (const [st, f] of [['vertex', c.vs], ['fragment', c.fs]] as const) {
      // glslang refuses ES < 310 for SPIR-V; the only rewrite applied here is the version line.
      const src = readFileSync(resolve(here, 'corpus', f), 'utf8').replace(/^#version 300 es/, '#version 310 es');
      const t0 = performance.now();
      const res: any = await glslang.compile(src, { stage: st, ...m.o });
      const t1 = performance.now();
      if (!res.spirv) { r[st] = { stage: 'glslang', error: JSON.stringify(res.diagnostics ?? res).slice(0, 300) }; continue; }
      try {
        const mod = naga.parseSpirv(res.spirv);
        const info = naga.validate(mod);
        const wgsl = naga.writeWgsl(mod, info);
        r[st] = { ok: true, glslangMs: t1 - t0, nagaMs: performance.now() - t1, spirvWords: res.spirv.length, wgslBytes: wgsl.length };
      } catch (e: any) { r[st] = { stage: 'naga-spv-in', error: String(e.formatted ?? e.message).slice(0, 300) }; }
    }
    row.modes[m.name] = r;
  }
  out.push(row);
  console.log(c.id.padEnd(34), modes.map((m) => `${m.name}: v=${row.modes[m.name].vertex.ok ? 'OK' : row.modes[m.name].vertex.stage} f=${row.modes[m.name].fragment.ok ? 'OK' : row.modes[m.name].fragment.stage}`).join('  '));
}
mkdirSync(resolve(here, 'out/glslang-naga'), { recursive: true });
writeFileSync(resolve(here, 'out/glslang-naga/results.json'), JSON.stringify(out, null, 1));
