// Root Vitest config: runs unit tests under js/ and tests/ (visual scenes are run by tests/visual/run.ts, not Vitest).
import { defineConfig } from 'vitest/config';

const exclude = ['tests/visual/out/**', '**/node_modules/**'];
/** Randomized runs against three (and against the fake engine runtime): CPU-bound, so they share one declared timeout. */
const DIFFERENTIAL = ['tests/math/**', 'tests/runtime/unit/**'];

export default defineConfig({
  test: {
    exclude,
    // Two projects so the one declared timeout below applies to a whole directory instead of per-test numbers.
    projects: [
      {
        extends: true,
        test: {
          name: 'unit',
          include: ['js/src/**/*.test.ts', 'tests/**/*.test.ts', 'tools/**/*.test.ts'],
          exclude: [...exclude, ...DIFFERENTIAL],
        },
      },
      {
        extends: true,
        test: {
          name: 'differential',
          include: ['tests/math/**/*.test.ts', 'tests/runtime/unit/**/*.test.ts'],
          // These are CPU-bound (1-4 s alone) and ~30 files run in parallel, so on a loaded machine one test can take 10x its quiet time
          // (36 s measured with twice as many busy processes as cores). Generous on purpose: a hang still fails, a slow machine does not.
          testTimeout: 120_000,
        },
      },
    ],
  },
});
