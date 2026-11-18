// Vite config serving the harness page; `locus3d` resolves to the package source so no build is needed.
import { defineConfig } from 'vite';
import { PATHS } from './config.ts';

export default defineConfig({
  root: PATHS.pageRoot,
  resolve: {
    alias: [
      { find: /^locus3d\/webgpu$/, replacement: PATHS.locusWebgpuEntry },
      { find: /^locus3d$/, replacement: PATHS.locusEntry },
    ],
  },
  server: { port: 0, fs: { strict: false } },
  logLevel: 'warn',
});
