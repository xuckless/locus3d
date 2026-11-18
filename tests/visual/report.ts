// Report model and writers: scene outcomes to report.json and a small report.html.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

/** `pending`: an expected-pending scene that failed (non-fatal). `unexpected-pass`: an expected-pending scene that passed (fatal: flip its `expected`). */
export type SceneStatus = 'pass' | 'fail' | 'error' | 'pending' | 'unexpected-pass';

export interface SceneReport {
  name: string;
  status: SceneStatus;
  /** Human-readable reason for fail/error; empty on pass. */
  message: string;
  tolerance: { pixelThreshold: number; maxDiffRatio: number };
  diffPixels: number | null;
  diffRatio: number | null;
  /** Output file names relative to the out dir. */
  files: { reference: string | null; candidate: string | null; diff: string | null };
  /** One line per capture attempt repeated after an infrastructure failure (never after a pixel mismatch); empty when none. */
  retries: string[];
}

export interface Report {
  mode: 'selfcheck' | 'compare';
  reference: string;
  candidate: string;
  profile: string;
  scenes: SceneReport[];
}

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

const img = (file: string | null) => (file ? `<img src="${esc(file)}" />` : '<em>none</em>');

export const writeReport = (outDir: string, report: Report): void => {
  writeFileSync(join(outDir, 'report.json'), JSON.stringify(report, null, 2) + '\n');
  const rows = report.scenes
    .map(
      (s) => `<section class="${s.status}"><h2>${esc(s.name)}: ${s.status}</h2>
${s.retries.length ? `<p class="retry">infrastructure retries: ${esc(s.retries.join(' | '))}</p>` : ''}
<p>${esc(s.message)}${s.diffRatio === null ? '' : ` (${s.diffPixels} px, ratio ${s.diffRatio.toFixed(5)}, max ${s.tolerance.maxDiffRatio})`}</p>
<div class="row"><figure>${img(s.files.reference)}<figcaption>${esc(report.reference)}</figcaption></figure>
<figure>${img(s.files.candidate)}<figcaption>${esc(report.candidate)}</figcaption></figure>
<figure>${img(s.files.diff)}<figcaption>diff</figcaption></figure></div></section>`,
    )
    .join('\n');
  const html = `<!doctype html><html><head><meta charset="utf-8"><title>locus3d visual report</title>
<style>body{font:14px sans-serif;margin:16px}.row{display:flex;gap:8px}figure{margin:0}section.pass h2{color:#080}section.fail h2,section.error h2,section.unexpected-pass h2{color:#b00}section.pending h2{color:#a60}</style></head>
<body><h1>Visual report (${report.mode}, profile ${esc(report.profile)})</h1>
${rows}</body></html>\n`;
  writeFileSync(join(outDir, 'report.html'), html);
};
