// Static file server for the test pages: one instance per isolation mode, so a page is served with or without COOP/COEP as its check declares.
import { createServer, type Server } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';

export type Isolation = 'isolated' | 'none';

const MIME: Record<string, string> = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json', '.wasm': 'application/wasm', '.css': 'text/css', '.png': 'image/png',
};

const HEADERS: Record<Isolation, Record<string, string>> = {
  isolated: { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp', 'Cache-Control': 'no-store' },
  none: { 'Cache-Control': 'no-store' },
};

/** Directories (relative to the site root) that may be served; the site root is the repo root locally and the rsync target on the Mac. */
export const SITE_DIRS = ['tests/crossbrowser/pages', 'tests/crossbrowser/out/built', 'spikes/s1-wgpu-worker', 'spikes/s2-shared-memory'] as const;

/** Serves `siteRoot` on a free port (all interfaces of the loopback, so `localhost` works over IPv4 and IPv6). */
export const startSite = (siteRoot: string, isolation: Isolation): Promise<{ server: Server; port: number }> =>
  new Promise((resolve) => {
    const server = createServer(async (req, res) => {
      const rel = normalize(decodeURIComponent(new URL(req.url ?? '/', 'http://x').pathname)).replace(/^([/\\]|\.\.[/\\])+/, '');
      const allowed = SITE_DIRS.some((d) => rel.startsWith(`${d}/`));
      try {
        if (!allowed) throw new Error('outside the site dirs');
        const body = await readFile(join(siteRoot, rel));
        res.writeHead(200, { 'Content-Type': MIME[extname(rel)] ?? 'application/octet-stream', ...HEADERS[isolation] });
        res.end(body);
      } catch { res.writeHead(404, HEADERS[isolation]); res.end('not found'); }
    });
    server.listen(0, () => resolve({ server, port: (server.address() as { port: number }).port }));
  });
