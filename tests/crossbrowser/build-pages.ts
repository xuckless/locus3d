// Builds the runtime-test page and the visual-harness page into out/built/ as static files, so they can be served locally and rsynced to the Mac (no vite there).
import { build } from 'vite';
import { join, resolve } from 'node:path';
import { PATHS } from '../visual/config.ts';

const OUT = join(import.meta.dirname, 'out/built');

/** page name -> source root and module aliases (the visual page resolves `locus3d` to the package source, as its vite.config.ts does). */
const PAGES = [
  { name: 'runtime', root: resolve(import.meta.dirname, '../runtime/page'), alias: [] },
  {
    name: 'visual', root: PATHS.pageRoot,
    alias: [{ find: /^locus3d\/webgpu$/, replacement: PATHS.locusWebgpuEntry }, { find: /^locus3d$/, replacement: PATHS.locusEntry }],
  },
] as const;

export const buildPages = async (): Promise<void> => {
  for (const p of PAGES) {
    await build({
      configFile: false, root: p.root, base: './', logLevel: 'warn',
      resolve: { alias: [...p.alias] },
      worker: { format: 'es' },
      build: { outDir: join(OUT, p.name), emptyOutDir: true, target: 'esnext', assetsInlineLimit: 0, minify: false },
    });
  }
};

if (process.argv[1] === import.meta.filename) await buildPages();
