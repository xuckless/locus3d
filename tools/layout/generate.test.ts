// Tests the generated output: committed files are fresh, TS tables match the layout, and Odin accepts them.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { renderAll } from './generate.ts';
import { schema } from './schema.ts';
import { Commit_State, Object_Chunk, Object_Groups, Object_Position, Real } from '../../js/src/abi/abi.ts';

const ROOT = resolve(import.meta.dirname, '../..');
const ODIN = join(ROOT, 'tools/toolchain/odin/odin');
const generated = renderAll(schema);

describe('generated files', () => {
  it('are up to date with the schema', () => {
    for (const [path, expected] of Object.entries(generated)) {
      expect(readFileSync(join(ROOT, path), 'utf8'), path).toBe(expected);
    }
  });

  it('start with the generated header naming the schema', () => {
    for (const text of Object.values(generated)) {
      expect(text.startsWith('// GENERATED FILE, DO NOT EDIT. Source: tools/layout/schema.ts.')).toBe(true);
    }
  });

  it('expose usable TS tables', () => {
    const p = Object_Position.fields.value;
    expect(p.index * Real.bytes).toBe(p.offset);
    expect(p.array).toBe(Real.array);
    expect(Object_Groups.fields.position.stride).toBe(Object_Position.stride);
    expect(Object_Chunk.fields.snap.stride).toBe(Object_Groups.stride);
    expect(Commit_State.Ready).toBe(2);
  });
});

/** Runs `odin check` for js_wasm32 on a package dir; returns exit status and output. */
function odinCheck(dir: string): { ok: boolean; out: string } {
  try {
    const out = execFileSync(ODIN, ['check', dir, '-no-entry-point', '-target:js_wasm32'], {
      env: { ...process.env, ODIN_ROOT: join(ROOT, 'tools/toolchain/odin') },
      encoding: 'utf8',
      stdio: 'pipe',
    });
    return { ok: true, out };
  } catch (e) {
    const err = e as { stdout?: string; stderr?: string };
    return { ok: false, out: `${err.stdout ?? ''}${err.stderr ?? ''}` };
  }
}

describe.skipIf(!existsSync(ODIN))('odin check (pinned toolchain)', () => {
  it('accepts the generated package, running every #assert', () => {
    const r = odinCheck(join(ROOT, 'core/abi'));
    expect(r.out).toBe('');
    expect(r.ok).toBe(true);
  });

  it('rejects the package when an offset is wrong', () => {
    const dir = mkdtempSync(join(tmpdir(), 'abi-bad-'));
    const text = generated['core/abi/abi.odin']!.replace('offset_of(Object_Node, parent) == ', 'offset_of(Object_Node, parent) == 4 + ');
    expect(text).not.toBe(generated['core/abi/abi.odin']);
    writeFileSync(join(dir, 'abi.odin'), text);
    expect(odinCheck(dir).ok).toBe(false);
  });
});
