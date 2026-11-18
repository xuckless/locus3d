// CLI: writes the generated Odin and TS files from schema.ts; `--check` fails if they are stale.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { renderOdin } from './emit-odin.ts';
import { renderTs } from './emit-ts.ts';
import { schema } from './schema.ts';
import type { Schema } from './types.ts';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const SCHEMA_PATH = 'tools/layout/schema.ts';
const HEADER = `// GENERATED FILE, DO NOT EDIT. Source: ${SCHEMA_PATH}. Regenerate with \`pnpm layout\`.\n`;

/** Every generated file: repo-relative path and its renderer. */
const OUTPUTS = [
  { path: 'core/abi/abi.odin', render: renderOdin },
  { path: 'js/src/abi/abi.ts', render: renderTs },
] as const;

/** Expected content of every output for a schema, keyed by repo-relative path. */
export function renderAll(s: Schema): Record<string, string> {
  return Object.fromEntries(OUTPUTS.map((o) => [o.path, o.render(s, HEADER)]));
}

function main(): void {
  const check = process.argv.includes('--check');
  const stale: string[] = [];
  for (const [path, expected] of Object.entries(renderAll(schema))) {
    const abs = resolve(ROOT, path);
    let actual: string | undefined;
    try {
      actual = readFileSync(abs, 'utf8');
    } catch {
      actual = undefined;
    }
    if (actual === expected) continue;
    if (check) stale.push(path);
    else {
      mkdirSync(dirname(abs), { recursive: true });
      writeFileSync(abs, expected);
      console.log(`wrote ${path}`);
    }
  }
  if (stale.length > 0) {
    console.error(`stale generated files (run \`pnpm layout\`):\n${stale.map((p) => `  ${p}`).join('\n')}`);
    process.exit(1);
  }
}

// Import-safe: tests import renderAll without running the CLI.
if (process.argv[1] === fileURLToPath(import.meta.url)) main();
