// Feeds the glue's Vulkan-GLSL output (out/naga/results.json `vk`) to (1) the prebuilt npm `naga-wasm` and
// (2) glslang-wasm (vulkan client) -> SPIR-V -> npm naga-wasm spv-in, then writes results for browser validation.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const here = resolve(import.meta.dirname, '..');
const npm = resolve(here, 'work/npm');
const naga: any = await import(pathToFileURL(resolve(npm, 'naga-wasm/package/dist/index.js')).href);
await naga.init({ module_or_path: readFileSync(resolve(npm, 'naga-wasm/package/dist/wasm/naga_bg.wasm')) });
const { createGlslang } = await import(pathToFileURL(resolve(npm, 'glslang-wasm/package/dist/index.js')).href);
const glslang = await createGlslang();
const base: any[] = JSON.parse(readFileSync(resolve(here, 'out/naga/results.json'), 'utf8'));
const median = (a: number[]) => a.slice().sort((x, y) => x - y)[a.length >> 1];
const DIAG = 'diagnostic(off, derivative_uniformity);\n';

for (const [cand, viaGlslang] of [['naga-wasm-npm', false], ['glslang+naga-spv', true]] as const) {
  const rows: any[] = [];
  for (const b of base) {
    if (!b.vk) continue;
    const row: any = { id: b.id, group: b.group, ok: false, errors: [], wgsl: {} };
    const run = async () => {
      const wgsl: any = {};
      for (const st of ['vertex', 'fragment'] as const) {
        const src: string = b.vk[st];
        let mod;
        if (viaGlslang) {
          const g: any = await glslang.compile(src, { stage: st, client: 'vulkan', spirvVersion: '1.3' });
          if (!g.spirv) throw Object.assign(new Error(JSON.stringify(g.diagnostics).slice(0, 300)), { phase: 'glslang' });
          mod = naga.parseSpirv(g.spirv);
        } else mod = naga.parseGlsl(src, { stage: st });
        const info = naga.validate(mod);
        wgsl[st] = DIAG + naga.writeWgsl(mod, info);
        mod.free?.(); info.free?.();
      }
      return wgsl;
    };
    try {
      row.wgsl = await run(); row.ok = true;
      const ts: number[] = [];
      for (let i = 0; i < 15; i++) { const t = performance.now(); await run(); ts.push(performance.now() - t); }
      row.medianMs = median(ts);
      row.io = null; // these wrappers expose no entry-point/uniform reflection for WGSL output
    } catch (e: any) { row.errors.push({ phase: e.phase ?? e.kind ?? '?', msg: String(e.formatted ?? e.message).slice(0, 300) }); }
    rows.push(row);
    console.log(cand.padEnd(18), b.id.padEnd(32), row.ok ? `OK ${row.medianMs.toFixed(1)}ms` : 'FAIL ' + JSON.stringify(row.errors).slice(0, 200));
  }
  mkdirSync(resolve(here, 'out', cand), { recursive: true });
  writeFileSync(resolve(here, 'out', cand, 'results.json'), JSON.stringify(rows));
}
