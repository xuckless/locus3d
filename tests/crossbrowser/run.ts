// Cross-browser runner (manual pre-release tool): for each browser, runs the collector locally or over ssh, evaluates the raw results and prints the check x browser matrix.
// Usage: pnpm test:crossbrowser [browser ...] [--checks=prefix,prefix]   (see README.md)
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { buildPages } from './build-pages.ts';
import { BROWSERS, type BrowserSpec } from './browsers.ts';
import type { Collected } from './collect.ts';
import { CHECKS } from './checks.ts';
import { evaluate, type Row } from './evaluate.ts';
import { SITE_DIRS } from './serve.ts';

const repoRoot = resolve(import.meta.dirname, '../..');
const outDir = join(import.meta.dirname, 'out');

/** Files the remote collector needs besides SITE_DIRS (it never imports evaluate.ts, so pngjs is not needed there). */
const COLLECTOR_FILES = ['collect', 'browsers', 'checks', 'serve', 'webdriver'].map((f) => `tests/crossbrowser/${f}.ts`).concat(['tests/visual/scenes.ts', 'tests/visual/scene.ts']);

const args = process.argv.slice(2);
const checkFilter = args.find((a) => a.startsWith('--checks='))?.slice(9).split(',');
const wantedBrowsers = args.filter((a) => !a.startsWith('--'));
const selectedBrowsers = wantedBrowsers.length === 0 ? BROWSERS : BROWSERS.filter((b) => wantedBrowsers.includes(b.id));
const selectedChecks = CHECKS.filter((c) => !checkFilter || checkFilter.some((p) => c.id.startsWith(p)));

type BrowserRun = { version: string; results: Record<string, Collected> };

const sh = (cmd: string, argv: string[], timeoutMs: number) => {
  const r = spawnSync(cmd, argv, { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024, timeout: timeoutMs, cwd: repoRoot, stdio: ['ignore', 'pipe', 'inherit'] });
  if (r.status !== 0) throw new Error(`${cmd} ${argv.slice(0, 3).join(' ')} failed (status ${r.status}, signal ${r.signal})`);
  return r.stdout;
};

const parseResult = (stdout: string): Record<string, Collected> => {
  const line = stdout.split('\n').reverse().find((l) => l.startsWith('RESULT '));
  if (!line) throw new Error('collector printed no RESULT line');
  return JSON.parse(line.slice(7));
};

const TOTAL_TIMEOUT_MS = 30 * 60_000;

const collectOn = (b: BrowserSpec): Record<string, Collected> => {
  const ids = selectedChecks.map((c) => c.id).join(',');
  if (b.host.kind === 'local') return parseResult(sh(process.execPath, ['tests/crossbrowser/collect.ts', '--browser', b.id, '--checks', ids, '--site', '.'].map((a) => a), TOTAL_TIMEOUT_MS));
  const { sshHost, remoteDir, nodeBin } = b.host;
  const ssh = (cmd: string, t = TOTAL_TIMEOUT_MS) => sh('ssh', ['-o', 'BatchMode=yes', sshHost, cmd], t);
  ssh(`mkdir -p ${remoteDir}`, 30_000);
  sh('rsync', ['-a', '--delete', '-R', '--exclude', 'node_modules', '--exclude', 'tests/crossbrowser/out/results*', ...SITE_DIRS.filter((d) => existsSync(join(repoRoot, d))).map((d) => `./${d}/`), `${sshHost}:${remoteDir}/`], 120_000);
  sh('rsync', ['-a', '-R', ...COLLECTOR_FILES.map((f) => `./${f}`), `${sshHost}:${remoteDir}/`], 60_000);
  return parseResult(ssh(`cd ${remoteDir} && ${nodeBin} tests/crossbrowser/collect.ts --browser ${b.id} --checks ${ids} --site .`));
};

if (selectedChecks.some((c) => c.page.includes('/out/built/'))) await buildPages();

const runs = new Map<string, BrowserRun>();
for (const b of selectedBrowsers) {
  console.error(`== ${b.id}: ${b.label}`);
  try {
    const results = collectOn(b);
    runs.set(b.id, { version: Object.values(results).map((r) => r.version).find((v) => v !== 'unknown') ?? 'unknown', results });
  } catch (e) {
    const message = `driver: ${e instanceof Error ? e.message : String(e)}`;
    runs.set(b.id, { version: 'unknown', results: Object.fromEntries(selectedChecks.map((c) => [c.id, { state: 'error', message, ms: 0, version: 'unknown' } as Collected])) });
  }
}

// Strip screenshots from the saved raw results (large); everything else is kept for RESULTS.md.
mkdirSync(outDir, { recursive: true });
const verdicts = new Map<string, Row[]>();
for (const [id, run] of runs) verdicts.set(id, selectedChecks.flatMap((c) => evaluate(c.id, run.results[c.id]!, run.results)));
writeFileSync(join(outDir, 'results.json'), JSON.stringify({ date: new Date().toISOString(), runs: Object.fromEntries([...runs].map(([id, r]) => [id, { version: r.version, verdicts: verdicts.get(id) }])) }, null, 2));

const MARK = { pass: 'pass', fail: 'FAIL', unsupported: 'unsupported', blocked: 'blocked' } as const;
const rowNames = [...new Set([...verdicts.values()].flatMap((rows) => rows.map((r) => r.name)))];
const header = ['check', ...[...runs].map(([id, r]) => `${id} ${r.version}`)];
const lines = [`| ${header.join(' | ')} |`, `|${header.map(() => '---').join('|')}|`];
for (const name of rowNames) {
  lines.push(`| ${[name, ...[...verdicts.values()].map((rows) => { const r = rows.find((x) => x.name === name); return r ? MARK[r.status] : '-'; })].join(' | ')} |`);
}
const detailLines = [...verdicts].flatMap(([id, rows]) => rows.filter((r) => r.status !== 'pass').map((r) => `- ${id} / ${r.name}: ${r.status}: ${r.detail}`));
const matrix = `${lines.join('\n')}\n\nNon-pass details:\n${detailLines.join('\n')}\n`;
writeFileSync(join(outDir, 'matrix.md'), matrix);
console.log(matrix);
process.exit([...verdicts.values()].some((rows) => rows.some((r) => r.status === 'fail' || r.status === 'blocked')) ? 1 : 0);
