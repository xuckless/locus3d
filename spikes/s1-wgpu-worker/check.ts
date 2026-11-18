// Serves this folder, loads index.html in headless Chromium, screenshots the canvas and asserts pixels. Exits non-zero on failure.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';
import { chromium } from '@playwright/test';
import { PNG } from 'pngjs';
import { CHROMIUM_PROFILES, DEFAULT_PROFILE } from '../../tests/visual/config.ts';

const here = import.meta.dirname;
const MIME: Record<string, string> = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const EXPECT = { clear: [26, 51, 102], triangle: [255, 128, 0] } as const; // (0.1,0.2,0.4) and (1,0.5,0) as 8-bit
const TOL = 3;
const TIMEOUT_MS = 15000;

const server = createServer(async (req, res) => {
  const rel = normalize(new URL(req.url ?? '/', 'http://x').pathname).replace(/^\/+/, '') || 'index.html';
  try {
    res.setHeader('content-type', MIME[extname(rel)] ?? 'application/octet-stream');
    res.end(await readFile(join(here, rel)));
  } catch { res.statusCode = 404; res.end(); }
}).listen(0);
const port = (server.address() as { port: number }).port;

// Uses the shared default profile (software Vulkan, the CI path); LOCUS_CHROMIUM_PROFILE=gpu selects the real GPU.
const profile = (process.env.LOCUS_CHROMIUM_PROFILE ?? DEFAULT_PROFILE) as keyof typeof CHROMIUM_PROFILES;
const browser = await chromium.launch({ args: [...CHROMIUM_PROFILES[profile]] });
let failed = false;
const fail = (m: string) => { console.error('FAIL:', m); failed = true; };
try {
  const page = await browser.newPage({ viewport: { width: 300, height: 300 } });
  page.on('console', (m) => console.log('[page]', m.text()));
  page.on('worker', (w) => { console.log('[worker started]', w.url()); });
  page.on('pageerror', (e) => fail(`pageerror ${e.message}`));
  await page.goto(`http://localhost:${port}/index.html`);

  const px = (png: PNG, x: number, y: number) => { const i = (png.width * y + x) * 4; return [png.data[i], png.data[i + 1], png.data[i + 2]]; };
  const near = (a: number[], b: readonly number[]) => a.every((v, i) => Math.abs(v - b[i]) <= TOL);

  // Poll until the center turns triangle-colored (the worker draws asynchronously after the adapter/device promises resolve).
  const start = Date.now();
  let png!: PNG;
  while (Date.now() - start < TIMEOUT_MS) {
    png = PNG.sync.read(await page.locator('#canvas').screenshot());
    if (near(px(png, 128, 128), EXPECT.triangle)) break;
    await page.waitForTimeout(200);
  }
  console.log('worker status:', await page.evaluate(() => document.body.dataset.worker));
  const center = px(png, 128, 128), corner = px(png, 3, 3), outside = px(png, 250, 250);
  console.log(`profile=${profile} size=${png.width}x${png.height} center=${center} corner=${corner} bottom-right=${outside}`);
  if (png.width !== 256 || png.height !== 256) fail(`unexpected screenshot size ${png.width}x${png.height}`);
  if (!near(center, EXPECT.triangle)) fail(`center ${center} != triangle ${EXPECT.triangle}`);
  if (!near(corner, EXPECT.clear)) fail(`corner ${corner} != clear ${EXPECT.clear}`);
  if (!near(outside, EXPECT.clear)) fail(`bottom-right ${outside} != clear ${EXPECT.clear}`);
} finally {
  await browser.close();
  server.close();
}
if (failed) process.exit(1);
console.log('PASS');
