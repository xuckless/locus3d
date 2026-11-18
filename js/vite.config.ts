// Vite library build for the locus3d package; one entry per export-map target.
import { resolve } from 'node:path';
import { defineConfig } from 'vite';

const entries = {
  index: 'src/index.ts',
  webgpu: 'src/webgpu.ts',
  tsl: 'src/tsl.ts',
  'addons/Addons': 'src/addons/Addons.ts',
};

export default defineConfig({
  build: {
    lib: {
      entry: Object.fromEntries(Object.entries(entries).map(([name, file]) => [name, resolve(import.meta.dirname, file)])),
      formats: ['es'],
    },
    minify: false,
    sourcemap: true,
  },
});
