// Runs tools/check-fast-properties.ts in a child node with --allow-natives-syntax (Vitest's own workers do not have the
// flag), so `pnpm test` fails when a facade class leaves V8 fast mode or stops sharing one map across instances.
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

/** The child imports the whole `locus3d` entry through tsx; this bounds that, not the check itself. */
const CHILD_TIMEOUT_MS = 120_000;

describe('V8 object shapes', () => {
  it('every facade class has fast properties and one map per class', () => {
    const script = join(import.meta.dirname, 'check-fast-properties.ts');
    let output = '';
    try {
      output = execFileSync(process.execPath, ['--allow-natives-syntax', '--import', 'tsx', script], { encoding: 'utf8', timeout: CHILD_TIMEOUT_MS, stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (e) {
      const err = e as { stdout?: string; stderr?: string };
      output = `${err.stdout ?? ''}${(err.stderr ?? '').split('\n').filter((l) => l.startsWith('FAIL')).join('\n')}`;
    }
    expect(output).toMatch(/\d+ classes checked, 0 failures/);
  }, CHILD_TIMEOUT_MS + 10_000);
});
