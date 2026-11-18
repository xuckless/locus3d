// Differential tests for the loader infrastructure (LoadingManager, Loader, Cache, LoaderUtils, FileLoader, the texture / animation / audio loaders, AudioContext) vs three@0.187.0.
// Each scenario is a whole sequence driven against the same scripted fake network and DOM on both implementations; the recorded sequence
// (callback order and arguments, manager events, network requests, cache contents, console output, unhandled errors) must be identical.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { coverage, firstDiff, LOCUS, REAL, snap, surface } from './diff-harness.ts';
import type { Lib } from './diff-harness.ts';
import { FakeAudioContext, FakeLoadingImage, FakeNet, FakeProgressEvent, FakeResponse, installFakeDom, installFakeNet, settleFakeClock, runOnFakeClock, takeImages, turn } from './fake-dom.ts';
import type { FakeRoute } from './fake-dom.ts';

// ---------------------------------------------------------------- scenario runner

/** Plain-data picture of anything a callback can receive. */
function d(v: unknown): unknown {
  if (v instanceof ArrayBuffer) return ['ArrayBuffer', Array.from(new Uint8Array(v))];
  if (v instanceof Blob) return ['Blob', v.size];
  if (v instanceof Error) {
    const r = (v as any).response;
    return { error: v.constructor.name, name: v.name, message: v.message, ...(r ? { status: r.status, url: r.url, isFakeResponse: r instanceof FakeResponse } : {}) };
  }
  if (v instanceof Promise) return 'Promise';
  if (v instanceof FakeProgressEvent) return { ...v };
  if (v instanceof FakeLoadingImage) return { ...(snap(v) as object), src: v.src };
  if (v !== null && typeof v === 'object' && (v as any).type && (v as any).target instanceof FakeLoadingImage) return { type: (v as any).type, target: 'img' };
  return snap(v);
}

interface Env {
  lib: any;
  net: FakeNet;
  log: unknown[];
  /** A callback that appends `[tag, ...args]` to the log. */
  cb: (tag: string) => (...args: unknown[]) => void;
  /** A manager whose four callbacks log under `mgr.*`. */
  manager: () => any;
  wait: (ms: number) => Promise<void>;
}

interface Scenario {
  routes?: Record<string, FakeRoute>;
  net?: { streams?: boolean; abortAny?: boolean; bitmaps?: boolean };
  /** Substrings the real three log must contain, so a scenario cannot pass by doing nothing. */
  must: string[];
  run: (env: Env) => void | Promise<void>;
}

async function play(lib: Lib, sc: Scenario): Promise<{ log: unknown[]; network: string[]; cache: unknown }> {
  const L = lib as any;
  const net = new FakeNet({ ...sc.routes });
  const log: unknown[] = [];
  installFakeDom();
  installFakeNet(net, sc.net);
  takeImages();
  L.Cache.enabled = false;
  L.Cache.clear();
  const env: Env = {
    lib: L, net, log,
    cb: (tag) => (...args) => { log.push([tag, ...args.map(d)]); },
    manager: () => {
      const m = new L.LoadingManager(env.cb('mgr.onLoad'), env.cb('mgr.onProgress'), env.cb('mgr.onError'));
      m.onStart = env.cb('mgr.onStart');
      return m;
    },
    wait: turn, // a fake-clock timer inside `play`: resolved by `runVirtual`
  };
  const { warn, error } = console;
  console.warn = (...a: unknown[]) => { log.push(['warn', ...a.map(d)]); };
  console.error = (...a: unknown[]) => { log.push(['error', ...a.map(d)]); };
  // Errors a loader rethrows into a promise (or throws from a timer) must be recorded, not reported by Vitest as unhandled.
  const rejections = process.listeners('unhandledRejection');
  const exceptions = process.listeners('uncaughtException');
  process.removeAllListeners('unhandledRejection');
  process.removeAllListeners('uncaughtException');
  process.on('unhandledRejection', (e) => { log.push(['unhandledRejection', d(e)]); });
  process.on('uncaughtException', (e) => { log.push(['uncaughtException', d(e)]); });
  vi.useFakeTimers();
  try {
    const onUncaught = (e: unknown) => { log.push(['uncaughtException', d(e)]); };
    await runOnFakeClock(sc.run(env), onUncaught);
    await settleFakeClock(onUncaught);
    const cache = { enabled: L.Cache.enabled, files: Object.fromEntries(Object.entries(L.Cache.files).map(([k, v]) => [k, d(v)])) };
    return { log, network: net.log, cache };
  } finally {
    vi.useRealTimers();
    console.warn = warn;
    console.error = error;
    process.removeAllListeners('unhandledRejection');
    process.removeAllListeners('uncaughtException');
    for (const l of rejections) process.on('unhandledRejection', l as any);
    for (const l of exceptions) process.on('uncaughtException', l as any);
    L.Cache.enabled = false;
    L.Cache.clear();
    vi.unstubAllGlobals();
  }
}

const groups: Array<[group: string, table: Record<string, Scenario>]> = [];
/** Declares a group of scenarios; they are registered together (after the surface tests) by `registerScenarios`. */
const scenarios = (group: string, table: Record<string, Scenario>): void => { groups.push([group, table]); };

function registerScenarios(): void {
  for (const [group, table] of groups) {
    describe(group, () => {
      for (const [name, sc] of Object.entries(table)) {
        it(`${name} matches three`, async () => {
          const real = await play(REAL, sc);
          const mine = await play(LOCUS, sc);
          const diff = firstDiff(mine, real);
          expect(diff, diff === undefined ? name : `${name}\nlocus3d: ${JSON.stringify(mine)}\nthree:   ${JSON.stringify(real)}`).toBeUndefined();
          const text = JSON.stringify(real);
          for (const m of sc.must) expect(text, `scenario must record ${m}`).toContain(m);
        });
      }
    });
  }
}

// ---------------------------------------------------------------- member coverage (every prototype member is actually called)

const CLASSES = ['LoadingManager', 'Loader', 'FileLoader', 'ImageLoader', 'ImageBitmapLoader', 'TextureLoader', 'CubeTextureLoader', 'DataTextureLoader', 'CompressedTextureLoader', 'AnimationLoader', 'AudioLoader'] as const;
const called = { real: new Set<string>(), mine: new Set<string>() };
const restores: Array<() => void> = [];

/** Wraps every own prototype method / getter of `lib`'s loader classes so each call is recorded. */
function instrument(lib: Lib, into: Set<string>): void {
  for (const cls of CLASSES) {
    const proto = (lib as any)[cls].prototype;
    for (const key of Object.getOwnPropertyNames(proto)) {
      if (key === 'constructor') continue;
      const desc = Object.getOwnPropertyDescriptor(proto, key)!;
      const tag = `${cls}.${key}`;
      if (typeof desc.value === 'function') {
        const original = desc.value;
        Object.defineProperty(proto, key, { ...desc, value: function (this: unknown, ...args: unknown[]) { into.add(tag); return original.apply(this, args); } });
      } else if (desc.get) {
        const original = desc.get;
        Object.defineProperty(proto, key, { ...desc, get: function (this: unknown) { into.add(tag); return original.call(this); } });
      }
      restores.push(() => Object.defineProperty(proto, key, desc));
    }
  }
}

// ---------------------------------------------------------------- surfaces

describe('loader surfaces', () => {
  beforeEach(() => installFakeNet(new FakeNet({}))); // ImageBitmapLoader warns while its constructor finds no fetch / createImageBitmap
  afterEach(() => vi.unstubAllGlobals());
  for (const name of CLASSES) surface(name);
  surface('LoaderUtils', false);
  surface('AudioContext', false);

  it('Cache has the same keys (in order), member kinds and arities as three', () => {
    const mine = LOCUS.Cache as Record<string, unknown>;
    const real = REAL.Cache as Record<string, unknown>;
    expect(Object.keys(mine)).toEqual(Object.keys(real));
    for (const k of Object.keys(real)) {
      expect(typeof mine[k], k).toBe(typeof real[k]);
      if (typeof real[k] === 'function') expect((mine[k] as Function).length, k).toBe((real[k] as Function).length);
    }
    expect(mine.enabled).toBe(false);
    expect(Object.keys(mine.files as object)).toEqual([]);
  });

  it('DefaultLoadingManager is a LoadingManager of its own library with three\'s own keys', () => {
    expect(LOCUS.DefaultLoadingManager).toBeInstanceOf(LOCUS.LoadingManager);
    expect(REAL.DefaultLoadingManager).toBeInstanceOf(REAL.LoadingManager);
    expect(Object.keys(LOCUS.DefaultLoadingManager)).toEqual(Object.keys(REAL.DefaultLoadingManager));
  });
});

// ---------------------------------------------------------------- LoadingManager, Loader, Cache, LoaderUtils (no network)

scenarios('LoadingManager', {
  'itemStart / itemEnd / itemError ordering across batches': {
    must: ['mgr.onStart', 'mgr.onProgress', 'mgr.onLoad', 'mgr.onError'],
    run: ({ lib, log, manager }) => {
      const m = manager();
      log.push(['keys', Object.keys(m)]);
      m.itemStart('a'); m.itemStart('b'); m.itemEnd('a'); m.itemError('b'); m.itemEnd('b');
      // a second batch starts a fresh onStart
      m.itemStart('c'); m.itemEnd('c');
      // ends past the total: onProgress keeps counting, onLoad only fires on equality
      m.itemEnd('stray'); m.itemEnd('stray2');
      m.itemStart('d');
      const bare = new lib.LoadingManager();
      log.push(['bare', Object.keys(bare), bare.onStart, bare.onLoad, bare.onProgress, bare.onError]);
      bare.itemStart('x'); bare.itemError('x'); bare.itemEnd('x');
    },
  },
  'callbacks assigned after construction replace the constructor ones': {
    must: ['late'],
    run: ({ lib, log, cb }) => {
      const m = new lib.LoadingManager(cb('ctor.onLoad'));
      m.onLoad = cb('late.onLoad');
      m.onStart = cb('late.onStart');
      m.onProgress = cb('late.onProgress');
      m.onError = cb('late.onError');
      m.itemStart('u'); m.itemError('u'); m.itemEnd('u');
      m.onStart = undefined; m.onProgress = undefined; m.onError = undefined; m.onLoad = undefined;
      m.itemStart('v'); m.itemError('v'); m.itemEnd('v');
      log.push(['end']);
    },
  },
  'resolveURL normalizes to NFC and applies the URL modifier': {
    must: ['modified'],
    run: ({ lib, log }) => {
      const m = new lib.LoadingManager();
      log.push(['plain', m.resolveURL('x/e\u0301.png'), m.resolveURL('x/\u00e9.png') === m.resolveURL('x/e\u0301.png'), m.resolveURL('')]);
      log.push(['chain', m.setURLModifier((u: string) => `modified:${u}`) === m]);
      log.push(['mod', m.resolveURL('x/e\u0301.png'), m.resolveURL('a')]);
      m.setURLModifier(undefined);
      log.push(['cleared', m.resolveURL('a')]);
      m.setURLModifier((u: string) => u.length > 1 ? u : '');
      log.push(['falsy', m.resolveURL('ab'), m.resolveURL('a')]);
      try { m.resolveURL(undefined); } catch (e) { log.push(['throws', d(e)]); }
    },
  },
  'handlers: add, get (first match wins), global regex lastIndex reset, remove': {
    must: ['removed', 'three'],
    run: ({ lib, log }) => {
      const m = new lib.LoadingManager();
      const one = { id: 'one' }; const two = { id: 'two' }; const three = { id: 'three' };
      const png = /\.png$/i; const global = /\.tga$/gi; const any = /\./;
      log.push(['add chain', m.addHandler(png, one) === m, m.addHandler(global, two) === m, m.addHandler(any, three) === m]);
      log.push(['get', m.getHandler('a.png'), m.getHandler('A.PNG'), m.getHandler('b.jpg'), m.getHandler('noext')]);
      // a global regex keeps lastIndex between test() calls unless the manager resets it
      log.push(['global', m.getHandler('x.tga'), m.getHandler('x.tga'), m.getHandler('y.tga'), global.lastIndex]);
      log.push(['remove chain', m.removeHandler(png) === m, m.removeHandler(/never/) === m, m.removeHandler(/\.png$/i) === m]);
      log.push(['removed', m.getHandler('a.png')]);
      m.addHandler(png, { id: 'second' });
      log.push(['readded', m.getHandler('a.png')]);
      log.push(['removeTwice', m.removeHandler(global).removeHandler(global).getHandler('x.tga')]);
    },
  },
  'abortController is created lazily, kept, and replaced by abort()': {
    must: ['aborted'],
    run: ({ lib, log }) => {
      const m = new lib.LoadingManager();
      log.push(['before', m._abortController]);
      const first = m.abortController;
      log.push(['same', first === m.abortController, m._abortController === first, first.signal.aborted]);
      first.signal.addEventListener('abort', () => log.push(['aborted event']));
      log.push(['abort chain', m.abort() === m, first.signal.aborted, m._abortController]);
      const second = m.abortController;
      log.push(['fresh', second !== first, second.signal.aborted]);
      m.abort(); m.abort();
      log.push(['aborted', second.signal.aborted]);
    },
  },
  'DefaultLoadingManager is shared by loaders created without a manager': {
    must: ['default.onLoad'],
    run: ({ lib, log, cb }) => {
      const dm = lib.DefaultLoadingManager;
      const saved = [dm.onStart, dm.onLoad, dm.onProgress, dm.onError];
      dm.onStart = cb('default.onStart'); dm.onLoad = cb('default.onLoad'); dm.onProgress = cb('default.onProgress'); dm.onError = cb('default.onError');
      const l1 = new lib.Loader(); const l2 = new lib.FileLoader(); const own = new lib.LoadingManager();
      log.push(['shared', l1.manager === dm, l2.manager === dm, new lib.Loader(own).manager === own, new lib.Loader(undefined).manager === dm]);
      l1.manager.itemStart('q'); l1.manager.itemEnd('q');
      [dm.onStart, dm.onLoad, dm.onProgress, dm.onError] = saved;
    },
  },
});

scenarios('Loader', {
  'defaults, setters and their chaining': {
    must: ['anonymous', '__DEFAULT'],
    run: ({ lib, log }) => {
      const l = new lib.Loader();
      log.push(['state', snap({ ...l, manager: undefined }), Object.keys(l), lib.Loader.DEFAULT_MATERIAL_NAME]);
      const headers = { Authorization: 'x' };
      log.push(['chain',
        l.setCrossOrigin('use-credentials') === l, l.setWithCredentials(true) === l, l.setPath('p/') === l, l.setResourcePath('r/') === l,
        l.setRequestHeader(headers) === l, l.setPriority('high') === l, l.setCache('no-store') === l, l.abort() === l]);
      log.push(['after', snap({ ...l, manager: undefined }), l.requestHeader === headers]);
      log.push(['base', l.load('u', () => {}), l.parse('x'), l.parse(), lib.Loader.prototype.load.length, lib.Loader.prototype.parse.length]);
      lib.Loader.DEFAULT_MATERIAL_NAME = 'changed';
      log.push(['static', lib.Loader.DEFAULT_MATERIAL_NAME]);
      lib.Loader.DEFAULT_MATERIAL_NAME = '__DEFAULT';
    },
  },
  'loadAsync resolves, rejects and forwards onProgress through a subclass': {
    must: ['resolved', 'rejected', 'progress'],
    run: async ({ lib, log }) => {
      class Sub extends lib.Loader {
        load(url: string, onLoad: (v: unknown) => void, onProgress?: (e: unknown) => void, onError?: (e: unknown) => void) {
          log.push(['load', url, typeof onLoad, typeof onProgress, typeof onError]);
          onProgress?.({ type: 'progress' });
          if (url === 'bad') onError!(new Error('nope')); else onLoad({ url });
        }
      }
      const s = new Sub();
      log.push(['resolved', await s.loadAsync('good', (e: unknown) => log.push(['progress', e]))]);
      try { await s.loadAsync('bad'); } catch (e) { log.push(['rejected', d(e)]); }
    },
  },
  'announces itself to the devtools hook when present': {
    must: ['observe'],
    run: ({ lib, log }) => {
      vi.stubGlobal('__THREE_DEVTOOLS__', { dispatchEvent: (e: any) => { log.push([e.type, e.detail?.constructor?.name, e.detail === last]); return true; } });
      let last: unknown;
      last = new lib.Loader();
      last = new lib.FileLoader();
    },
  },
});

scenarios('Cache', {
  'disabled by default; add/get/remove/clear when enabled': {
    must: ['image:b'],
    run: ({ lib, log }) => {
      const c = lib.Cache;
      log.push(['off', c.enabled, c.files]);
      c.add('file:a', 1);
      log.push(['ignored', c.get('file:a'), c.files]);
      c.enabled = true;
      const files = c.files;
      c.add('file:a', 1); c.add('image:b', { x: 2 }); c.add('file:a', 3);
      log.push(['added', c.get('file:a'), c.get('image:b'), c.get('missing'), c.files, c.files === files]);
      c.remove('file:a'); c.remove('never');
      log.push(['removed', c.get('file:a'), Object.keys(c.files)]);
      c.clear();
      log.push(['cleared', Object.keys(c.files), c.files === files]);
      c.enabled = false;
      c.files.direct = 5;
      log.push(['direct', c.get('direct')]);
      c.remove('direct');
    },
  },
  'blob: URLs are never cached; malformed keys are': {
    must: ['https://x/y'],
    run: ({ lib, log }) => {
      const c = lib.Cache;
      c.enabled = true;
      for (const key of ['file:blob:https://x/y', 'image:blob:null/abc', 'blob:https://x/y', 'file:https://x/y', 'noprefix', 'file:', ':', 'file:blob:', 'file:BLOB:https://x', 'image:data:text/plain,hi']) {
        c.add(key, key);
        log.push([key, c.get(key)]);
      }
      log.push(['files', Object.keys(c.files)]);
    },
  },
});

scenarios('LoaderUtils', {
  'extractUrlBase and resolveURL over a table of inputs': {
    must: ['https://h.com/a/'],
    run: ({ lib, log }) => {
      const U = lib.LoaderUtils;
      for (const u of ['', 'a', '/a', 'a/b.png', 'https://h.com/a/b.png', 'x/', '/', './x/y', 'c:\\a\\b']) log.push(['base', u, U.extractUrlBase(u)]);
      const urls = ['', undefined, null, 5, 'img.png', '/img.png', '//cdn.com/i.png', 'http://a/b', 'HTTPS://A/b', 'ftp://a/b', 'data:image/png;base64,AA==', 'data:nocomma', 'DATA:x,y', 'blob:http://x/uuid', 'BLOB:x', '../up.png'];
      for (const path of ['', 'models/', 'http://h.com/a/b/', 'HTTPS://h.com:8080/x/', 'file:///x/']) {
        for (const u of urls) log.push(['resolve', path, u, U.resolveURL(u, path)]);
      }
    },
  },
});

// ---------------------------------------------------------------- FileLoader

const FILE = { 'a.txt': { chunks: ['hello ', 'world'], headers: { 'Content-Length': '11' } } } satisfies Record<string, FakeRoute>;
const loadFile = (env: Env, url = 'a.txt', setup?: (l: any) => void, m = env.manager()) => {
  const l = new env.lib.FileLoader(m);
  setup?.(l);
  l.load(url, env.cb('onLoad'), env.cb('onProgress'), env.cb('onError'));
  return l;
};

scenarios('FileLoader', {
  'streamed text with Content-Length: progress events, manager order, request fields': {
    routes: FILE,
    must: ['"lengthComputable":true', 'hello world', 'mgr.onLoad', 'fetch a.txt'],
    run: (env) => { loadFile(env); },
  },
  'streamed body without Content-Length reports lengthComputable false': {
    routes: { 'a.txt': { chunks: ['ab', 'cd', 'ef'] } },
    must: ['"lengthComputable":false', 'abcdef'],
    run: (env) => { loadFile(env); },
  },
  'X-File-Size wins over Content-Length; bad or zero lengths are not computable': {
    routes: {
      'size.txt': { chunks: ['abc'], headers: { 'X-File-Size': '3', 'Content-Length': '99' } },
      'bad.txt': { chunks: ['abc'], headers: { 'Content-Length': 'abc' } },
      'zero.txt': { chunks: ['abc'], headers: { 'Content-Length': '0' } },
      'float.txt': { chunks: ['abc'], headers: { 'Content-Length': '3.9x' } },
    },
    must: ['"total":3'],
    run: (env) => { for (const u of ['size.txt', 'bad.txt', 'zero.txt', 'float.txt']) loadFile(env, u); },
  },
  'every responseType': {
    routes: {
      'bin1': { chunks: [Uint8Array.of(1, 2, 3), Uint8Array.of(4)] },
      'bin2': { chunks: [Uint8Array.of(1, 2, 3), Uint8Array.of(4)] },
      'bin3': { chunks: [Uint8Array.of(1, 2, 3), Uint8Array.of(4)] },
      'j.json': { chunks: ['{"a":', '[1,2]}'] },
      'doc.html': { chunks: ['<p>hi</p>'] },
      'empty': { chunks: [] },
      'bad.json': { chunks: ['{oops'] },
    },
    must: ['ArrayBuffer', 'Blob', '"a"', 'parsed', 'SyntaxError'],
    run: (env) => {
      loadFile(env, 'bin1', (l) => l.setResponseType('arraybuffer'));
      loadFile(env, 'bin2', (l) => l.setResponseType('blob'));
      loadFile(env, 'j.json', (l) => l.setResponseType('json'));
      loadFile(env, 'doc.html', (l) => l.setResponseType('document').setMimeType('text/html'));
      loadFile(env, 'empty', (l) => l.setResponseType('arraybuffer'));
      loadFile(env, 'empty');
      loadFile(env, 'bad.json', (l) => l.setResponseType('json'));
      loadFile(env, 'bin3', (l) => l.setResponseType('weird'));
      env.log.push(['setters', new env.lib.FileLoader().setMimeType('x/y').mimeType, new env.lib.FileLoader().setResponseType('json').responseType]);
    },
  },
  'mimeType charset sniffing of text bodies': {
    routes: {
      'u16': { chunks: [Uint8Array.of(104, 0, 105, 0)] },
      'latin': { chunks: [Uint8Array.of(0xe9, 0x41)] },
      'plain': { chunks: [Uint8Array.of(0xc3, 0xa9)] },
      'plain2': { chunks: [Uint8Array.of(0xc3, 0xa9)] },
      'plain3': { chunks: [Uint8Array.of(0xc3, 0xa9)] },
    },
    must: ['hi', 'RangeError'],
    run: (env) => {
      loadFile(env, 'u16', (l) => l.setMimeType('text/plain;charset=utf-16le'));
      loadFile(env, 'latin', (l) => l.setMimeType('text/plain; charset="ISO-8859-1"'));
      loadFile(env, 'plain', (l) => l.setMimeType('text/plain'));
      loadFile(env, 'plain2', (l) => l.setMimeType('text/plain;charset='));
      loadFile(env, 'plain3', (l) => l.setMimeType('text/plain;charset=bogus-label'));
    },
  },
  'responseType and mimeType are recorded when load() starts': {
    routes: { 'j.json': { chunks: ['[1]'], delay: 2 } },
    must: ['[1]'],
    run: (env) => {
      const l = loadFile(env, 'j.json', (x) => x.setResponseType('json'));
      l.setResponseType('arraybuffer').setMimeType('text/plain;charset=utf-16le'); // after load(): must not affect the request in flight
    },
  },
  'HTTP error statuses, network failure and stream failure': {
    routes: {
      'missing': { status: 404, statusText: 'Not Found', chunks: ['<html>not found</html>'] },
      'boom': { status: 500, statusText: 'Server Error' },
      'created': { status: 201, statusText: 'Created', chunks: ['x'] },
      'net': { networkError: 'Failed to fetch' },
      'cut': { chunks: ['abc', 'def', 'ghi'], streamErrorAt: { index: 1, message: 'connection reset' } },
    },
    must: ['HttpError', 'responded with 404', 'responded with 201', 'Failed to fetch', 'connection reset', 'isFakeResponse'],
    run: (env) => { for (const u of ['missing', 'boom', 'created', 'net', 'cut', 'unrouted']) loadFile(env, u); },
  },
  'status 0 counts as success and warns; no body / no ReadableStream returns the response whole': {
    routes: {
      'file0': { status: 0, chunks: ['zero'] },
      'nobody': { hasBody: false, chunks: ['no ', 'body'], headers: { 'Content-Length': '7' } },
    },
    must: ['HTTP Status 0', 'no body'],
    run: (env) => { loadFile(env, 'file0'); loadFile(env, 'nobody'); },
  },
  'without ReadableStream there are no progress events': {
    routes: FILE,
    net: { streams: false },
    must: ['hello world'],
    run: (env) => { loadFile(env); },
  },
  'abort() in the middle of a stream; the loader works again afterwards': {
    routes: { 'big': { chunks: ['1', '2', '3', '4'], chunkDelay: 1 }, 'a.txt': { chunks: ['again'] } },
    must: ['AbortError', 'again', 'abort returns self'],
    run: async (env) => {
      const l = loadFile(env, 'big');
      env.net.onChunk = (_u, i) => { if (i === 1) env.log.push(['abort returns self', l.abort() === l]); };
      await env.wait(40);
      l.load('a.txt', env.cb('onLoad2'), undefined, env.cb('onError2'));
    },
  },
  'abort() before the headers arrive and with no request in flight': {
    routes: { 'slow': { chunks: ['x'], delay: 5 } },
    must: ['AbortError'],
    run: (env) => {
      const l = loadFile(env, 'slow');
      l.abort();
      new env.lib.FileLoader(env.manager()).abort();
    },
  },
  'manager.abort() cancels loads through AbortSignal.any, and not without it': {
    routes: { 'big': { chunks: ['1', '2', '3'], chunkDelay: 1 } },
    must: ['AbortError'],
    run: async (env) => {
      const m = env.manager();
      loadFile(env, 'big', undefined, m);
      env.net.onChunk = (_u, i) => { if (i === 0) m.abort(); };
      await env.wait(30);
      env.log.push(['again', m.abortController.signal.aborted]);
    },
  },
  'manager.abort() is ignored when AbortSignal.any is missing': {
    routes: { 'big': { chunks: ['1', '2', '3'], chunkDelay: 1 } },
    net: { abortAny: false },
    must: ['"123"'],
    run: (env) => {
      const m = env.manager();
      loadFile(env, 'big', undefined, m);
      env.net.onChunk = (_u, i) => { if (i === 0) m.abort(); };
    },
  },
  'concurrent duplicate URLs share one fetch; only the first starts a manager item': {
    routes: { 'a.txt': { chunks: ['x', 'y'], delay: 3, headers: { 'Content-Length': '2' } } },
    must: ['onLoad2', 'onProgress3'],
    run: (env) => {
      const m = env.manager();
      const a = new env.lib.FileLoader(m); const b = new env.lib.FileLoader(m); const c = new env.lib.FileLoader(m);
      a.load('a.txt', env.cb('onLoad1'), env.cb('onProgress1'), env.cb('onError1'));
      b.load('a.txt', env.cb('onLoad2'), env.cb('onProgress2'), env.cb('onError2'));
      c.load('a.txt', env.cb('onLoad3'), env.cb('onProgress3')); // no onError, no onLoad on the next one
      new env.lib.FileLoader(m).load('a.txt');
    },
  },
  'concurrent duplicates all get the error, in order': {
    routes: { 'a.txt': { status: 503, statusText: 'Unavailable', delay: 3 } },
    must: ['onError2', 'responded with 503'],
    run: (env) => {
      const m = env.manager();
      for (const n of [1, 2, 3]) new env.lib.FileLoader(m).load('a.txt', env.cb(`onLoad${n}`), env.cb(`onProgress${n}`), env.cb(`onError${n}`));
    },
  },
  'a failed URL can be requested again': {
    routes: { 'a.txt': { status: 500, statusText: 'x' } },
    must: ['onError1', 'onLoad2'],
    run: async (env) => {
      const m = env.manager();
      new env.lib.FileLoader(m).load('a.txt', env.cb('onLoad1'), undefined, env.cb('onError1'));
      await env.wait(10);
      env.net.routes['a.txt'] = { chunks: ['fine'] };
      new env.lib.FileLoader(m).load('a.txt', env.cb('onLoad2'), undefined, env.cb('onError2'));
    },
  },
  'cache: filled on success only, hit via timer, shared by loaders, blob URLs skipped': {
    routes: { 'a.txt': { chunks: ['cached text'] }, 'bad': { status: 404 }, 'blob:http://x/uuid': { chunks: ['blob body'] } },
    must: ['file:a.txt', 'cached text', 'blob body'],
    run: async (env) => {
      env.lib.Cache.enabled = true;
      const m = env.manager();
      const first = loadFile(env, 'a.txt', undefined, m);
      await env.wait(15);
      env.log.push(['cache after first', Object.keys(env.lib.Cache.files)]);
      loadFile(env, 'a.txt', undefined, m); // hit: itemStart now, onLoad / itemEnd from a timer
      env.log.push(['sync after hit']);
      await env.wait(15);
      loadFile(env, 'bad', undefined, m);
      loadFile(env, 'blob:http://x/uuid', undefined, m);
      await env.wait(15);
      first.setPath('').load('a.txt', env.cb('viaFirst'));
      await env.wait(15);
      env.log.push(['cache end', Object.keys(env.lib.Cache.files)]);
    },
  },
  'cache hit with a throwing onLoad leaves the manager item open': {
    routes: { 'a.txt': { chunks: ['x'] } },
    must: ['uncaughtException', 'boom'],
    run: async (env) => {
      env.lib.Cache.enabled = true;
      const m = env.manager();
      loadFile(env, 'a.txt', undefined, m);
      await env.wait(15);
      new env.lib.FileLoader(m).load('a.txt', () => { throw new Error('boom'); });
      await env.wait(15);
    },
  },
  'path, URL modifier, undefined url, request headers, credentials, priority and cache mode': {
    routes: { 'base/a.txt': { chunks: ['pathed'] }, '': { chunks: ['empty url'] }, 'mod:other.txt': { chunks: ['modified'] }, 'x.txt': { chunks: ['h'] } },
    must: ['pathed', 'empty url', 'modified', 'credentials\\":\\"include', 'priority\\":\\"high', 'no-store', 'x-token'],
    run: (env) => {
      loadFile(env, 'a.txt', (l) => l.setPath('base/'));
      new env.lib.FileLoader().load(undefined, env.cb('onLoad.undefinedUrl'));
      const m = env.manager();
      m.setURLModifier((u: string) => `mod:${u}`);
      loadFile(env, 'other.txt', undefined, m);
      loadFile(env, 'x.txt', (l) => l.setRequestHeader({ 'X-Token': 'abc', Accept: 'text/plain' }).setWithCredentials(true).setPriority('high').setCache('no-store'));
      // path undefined: the path prefix is skipped
      loadFile(env, 'x.txt', (l) => { l.path = undefined; });
    },
  },
  'data and blob style URLs are fetched as given': {
    routes: { 'data:text/plain;base64,aGk=': { chunks: ['hi'] }, 'data:text/plain,raw': { status: 0, chunks: ['raw'] }, 'blob:null/abc': { chunks: ['blobbed'] } },
    must: ['"hi"', 'raw', 'blobbed'],
    run: (env) => { for (const u of ['data:text/plain;base64,aGk=', 'data:text/plain,raw', 'blob:null/abc']) loadFile(env, u); },
  },
  'a throwing onLoad: later duplicates are skipped, the error is rethrown into the promise chain': {
    routes: { 'a.txt': { chunks: ['x'], delay: 2 } },
    must: ['unhandledRejection', 'bang', 'onLoad1'],
    run: (env) => {
      const m = env.manager();
      new env.lib.FileLoader(m).load('a.txt', env.cb('onLoad1'), undefined, env.cb('onError1'));
      new env.lib.FileLoader(m).load('a.txt', () => { throw new Error('bang'); }, undefined, env.cb('onError2'));
      new env.lib.FileLoader(m).load('a.txt', env.cb('onLoad3'), undefined, env.cb('onError3'));
    },
  },
  'a throwing onError is rethrown too': {
    routes: { 'a.txt': { status: 500 } },
    must: ['unhandledRejection', 'in onError'],
    run: (env) => { new env.lib.FileLoader(env.manager()).load('a.txt', undefined, undefined, () => { throw new Error('in onError'); }); },
  },
  'loads without callbacks and loadAsync': {
    routes: { 'a.txt': { chunks: ['async text'], headers: { 'Content-Length': '10' } }, 'bad': { status: 404, statusText: 'NF' } },
    must: ['async text', 'rejected', 'progress'],
    run: async (env) => {
      new env.lib.FileLoader().load('a.txt');
      new env.lib.FileLoader().load('bad');
      const l = new env.lib.FileLoader(env.manager());
      env.log.push(['resolved', await l.loadAsync('a.txt', env.cb('progress'))]);
      try { await l.loadAsync('bad'); } catch (e) { env.log.push(['rejected', d(e)]); }
    },
  },
});

// ---------------------------------------------------------------- ImageLoader, ImageBitmapLoader

const logImages = (env: Env, tag: string) => env.log.push([tag, takeImages().map((i) => d(i))]);

scenarios('ImageLoader', {
  'load: element setup, event order, manager items and no cache entry when the cache is off': {
    must: ['mgr.onLoad', '"fetchPriority":"auto"', 'anonymous'],
    run: async (env) => {
      const loader = new env.lib.ImageLoader(env.manager());
      const img = loader.load('tex.png', env.cb('onLoad'), env.cb('onProgress'), env.cb('onError'));
      env.log.push(['returned', d(img)]);
      await env.wait(10);
      logImages(env, 'images');
      const again = loader.load('tex.png', env.cb('onLoad2'));
      env.log.push(['second element', again !== img]);
    },
  },
  'crossOrigin, priority and data: URLs': {
    must: ['use-credentials', 'low', 'data:image/png'],
    run: async (env) => {
      const loader = new env.lib.ImageLoader(env.manager());
      loader.setCrossOrigin('use-credentials').setPriority('low');
      loader.load('a.png');
      loader.load('data:image/png;base64,AAAA');
      loader.setCrossOrigin(undefined);
      loader.load('b.png');
      await env.wait(10);
      logImages(env, 'images');
    },
  },
  'path and URL modifier; a missing url argument': {
    must: ['mod:img/a.png'],
    run: async (env) => {
      const m = env.manager();
      m.setURLModifier((u: string) => `mod:${u}`);
      new env.lib.ImageLoader(m).setPath('img/').load('a.png');
      new env.lib.ImageLoader(m).load(undefined as unknown as string);
      await env.wait(10);
      logImages(env, 'images');
    },
  },
  'error: onError gets the event, cache entry removed, itemError then itemEnd': {
    must: ['mgr.onError', '"type":"error"'],
    run: async (env) => {
      env.lib.Cache.enabled = true;
      const loader = new env.lib.ImageLoader(env.manager());
      loader.load('broken.png', env.cb('onLoad'), undefined, env.cb('onError'));
      env.log.push(['cache during', Object.keys(env.lib.Cache.files)]);
      await env.wait(10);
      env.log.push(['cache after', Object.keys(env.lib.Cache.files)]);
      logImages(env, 'images');
    },
  },
  'cache: loads joining an incomplete image share its events; complete images answer from a timer': {
    must: ['join1', 'cached'],
    run: async (env) => {
      env.lib.Cache.enabled = true;
      const m = env.manager();
      const loader = new env.lib.ImageLoader(m);
      const first = loader.load('slow.png', env.cb('first.onLoad'), undefined, env.cb('first.onError'));
      const j1 = loader.load('slow.png', env.cb('join1.onLoad'), undefined, env.cb('join1.onError'));
      const j2 = loader.load('slow.png', undefined, undefined, env.cb('join2.onError'));
      env.log.push(['identity', j1 === first, j2 === first, Object.keys(env.lib.Cache.files)]);
      await env.wait(15);
      const c = loader.load('slow.png', env.cb('cached.onLoad'));
      env.log.push(['cached identity', c === first]);
      await env.wait(10);
      logImages(env, 'images');
    },
  },
  'cache: joined loads of a broken image are all told, the entry is dropped and a retry loads again': {
    must: ['join.onError', 'retry.onError'],
    run: async (env) => {
      env.lib.Cache.enabled = true;
      const m = env.manager();
      const loader = new env.lib.ImageLoader(m);
      loader.load('slowbroken.png', env.cb('first.onLoad'), undefined, env.cb('first.onError'));
      loader.load('slowbroken.png', env.cb('join.onLoad'), undefined, env.cb('join.onError'));
      await env.wait(15);
      loader.load('slowbroken.png', env.cb('retry.onLoad'), undefined, env.cb('retry.onError'));
      await env.wait(15);
      logImages(env, 'images');
    },
  },
  'without the cache concurrent loads of one URL are independent': {
    must: ['a.onLoad', 'b.onLoad'],
    run: async (env) => {
      const loader = new env.lib.ImageLoader(env.manager());
      const a = loader.load('same.png', env.cb('a.onLoad'));
      const b = loader.load('same.png', env.cb('b.onLoad'));
      env.log.push(['distinct', a !== b]);
      await env.wait(10);
    },
  },
});

scenarios('ImageBitmapLoader', {
  'load: fetch options, createImageBitmap options, manager items': {
    routes: { 'a.png': { chunks: ['abc', 'defg'] } },
    must: ['createImageBitmap 7', 'colorSpaceConversion', 'mgr.onLoad', 'same-origin'],
    run: async (env) => {
      const l = new env.lib.ImageBitmapLoader(env.manager());
      env.log.push(['state', snap({ ...l, manager: undefined }), l.isImageBitmapLoader]);
      env.log.push(['ret', l.load('a.png', env.cb('onLoad'), env.cb('onProgress'), env.cb('onError'))]);
      await env.wait(10);
      env.log.push(['setOptions', l.setOptions({ imageOrientation: 'flipY', colorSpaceConversion: 'default' }) === l]);
      l.load('a.png', env.cb('onLoad2'));
      await env.wait(10);
    },
  },
  'credentials follow withCredentials and crossOrigin; headers, priority and cache mode are passed': {
    routes: { 'a.png': { chunks: ['x'] } },
    must: ['credentials\\":\\"include', 'X-A', 'priority\\":\\"high', 'reload'],
    run: async (env) => {
      const l = new env.lib.ImageBitmapLoader(env.manager());
      l.load('a.png');
      l.setWithCredentials(true); l.load('a.png');
      l.setWithCredentials(false).setCrossOrigin('use-credentials'); l.load('a.png');
      l.setCrossOrigin('anonymous').setRequestHeader({ 'X-A': '1' }).setPriority('high').setCache('reload'); l.load('a.png');
      await env.wait(10);
    },
  },
  'an undecodable image reports through onError, manager and the cached promise': {
    routes: { 'empty.png': { chunks: [] }, 'ok.png': { chunks: ['abc'] } },
    must: ['could not be decoded', 'mgr.onError'],
    run: async (env) => {
      const l = new env.lib.ImageBitmapLoader(env.manager());
      l.load('empty.png', env.cb('onLoad'), undefined, env.cb('onError'));
      await env.wait(10);
      l.load('ok.png', env.cb('ok.onLoad'));
      await env.wait(10);
    },
  },
  'cache: the in-flight promise is shared, errors reach joined loads, the bitmap is then served from a timer': {
    routes: { 'a.png': { chunks: ['abcd'], delay: 3 }, 'empty.png': { chunks: [], delay: 3 } },
    must: ['join.onLoad', 'join.onError', 'image-bitmap:a.png'],
    run: async (env) => {
      env.lib.Cache.enabled = true;
      const l = new env.lib.ImageBitmapLoader(env.manager());
      l.load('a.png', env.cb('first.onLoad'));
      l.load('a.png', env.cb('join.onLoad'), undefined, env.cb('join.onError'));
      env.log.push(['keys during', Object.keys(env.lib.Cache.files)]);
      await env.wait(15);
      l.load('a.png', env.cb('later.onLoad'));
      env.log.push(['sync']);
      await env.wait(10);
      l.load('empty.png', env.cb('e1.onLoad'), undefined, env.cb('e1.onError'));
      l.load('empty.png', env.cb('join.onLoad'), undefined, env.cb('join.onError'));
      await env.wait(15);
      env.log.push(['keys end', Object.keys(env.lib.Cache.files)]);
    },
  },
  'abort() cancels a request in flight and the loader can be used again': {
    routes: { 'a.png': { chunks: ['abc'], delay: 5 } },
    must: ['AbortError', 'again'],
    run: async (env) => {
      const l = new env.lib.ImageBitmapLoader(env.manager());
      l.load('a.png', env.cb('onLoad'), undefined, env.cb('onError'));
      env.log.push(['abort', l.abort() === l]);
      await env.wait(15);
      l.load('a.png', env.cb('again'));
    },
  },
  'manager.abort() cancels it only when AbortSignal.any exists': {
    routes: { 'a.png': { chunks: ['abc'], delay: 5 } },
    net: { abortAny: false },
    must: ['onLoad'],
    run: async (env) => {
      const m = env.manager();
      new env.lib.ImageBitmapLoader(m).load('a.png', env.cb('onLoad'), undefined, env.cb('onError'));
      m.abort();
      await env.wait(15);
    },
  },
  'warns at construction without createImageBitmap or fetch': {
    net: { bitmaps: false },
    must: ['createImageBitmap() not supported', 'fetch() not supported'],
    run: (env) => {
      new env.lib.ImageBitmapLoader();
      vi.stubGlobal('fetch', undefined);
      new env.lib.ImageBitmapLoader();
    },
  },
});

// ---------------------------------------------------------------- texture loaders

const TEXTURE_ROUTES = {};

scenarios('TextureLoader', {
  'texture is returned at once and filled when the image arrives': {
    routes: TEXTURE_ROUTES,
    must: ['mgr.onLoad', 'version'],
    run: async (env) => {
      const loader = new env.lib.TextureLoader(env.manager());
      const t = loader.load('t.png', env.cb('onLoad'), env.cb('onProgress'), env.cb('onError'));
      env.log.push(['returned', d(t), t.version]);
      await env.wait(10);
      env.log.push(['after', d(t), t.version]);
    },
  },
  'settings reach the image loader; onLoad is optional; errors reach onError': {
    must: ['use-credentials', 'high', 'p/t.png', 'onError'],
    run: async (env) => {
      const loader = new env.lib.TextureLoader(env.manager()).setPath('p/').setCrossOrigin('use-credentials').setPriority('high').setCache('reload');
      loader.load('t.png');
      loader.load('broken.png', env.cb('onLoad'), undefined, env.cb('onError'));
      await env.wait(10);
      logImages(env, 'images');
    },
  },
  'a shared cached image gives two textures': {
    must: ['t1', 't2'],
    run: async (env) => {
      env.lib.Cache.enabled = true;
      const loader = new env.lib.TextureLoader(env.manager());
      const a = loader.load('slow.png', env.cb('t1'));
      const b = loader.load('slow.png', env.cb('t2'));
      env.log.push(['distinct textures', a !== b]);
      await env.wait(15);
      env.log.push(['shared image', a.image === b.image]);
    },
  },
});

scenarios('CubeTextureLoader', {
  'six faces land at their own index whatever order they finish in': {
    must: ['mgr.onLoad', 'onLoad'],
    run: async (env) => {
      const loader = new env.lib.CubeTextureLoader(env.manager()).setPath('cube/');
      const t = loader.load(['slow_px.png', 'nx.png', 'slow_py.png', 'ny.png', 'pz.png', 'nz.png'], env.cb('onLoad'), env.cb('onProgress'), env.cb('onError'));
      env.log.push(['returned', d(t), t.version]);
      await env.wait(20);
      env.log.push(['after', d(t), t.version, t.images.map((i: FakeLoadingImage) => i.src)]);
    },
  },
  'fewer than six urls never completes; an error is reported per face': {
    must: ['onError'],
    run: async (env) => {
      const loader = new env.lib.CubeTextureLoader(env.manager());
      const short = loader.load(['a.png', 'b.png', 'c.png'], env.cb('short.onLoad'));
      loader.load(['a.png', 'broken1.png', 'c.png', 'broken2.png', 'e.png', 'f.png'], env.cb('onLoad'), undefined, env.cb('onError'));
      await env.wait(20);
      env.log.push(['short', d(short)]);
    },
  },
});

scenarios('DataTextureLoader', {
  'applies every kind of parsed data and passes texData to onLoad': {
    routes: {
      'image': { chunks: [JSON.stringify({ image: { data: [1, 2], width: 2, height: 1 }, format: 1023, type: 1009, wrapS: 1000, magFilter: 1003 })] },
      'data': { chunks: [JSON.stringify({ data: [5, 6, 7, 8], width: 2, height: 2, colorSpace: 'srgb', flipY: true, anisotropy: 4, generateMipmaps: true })] },
      'mips': { chunks: [JSON.stringify({ data: [1], width: 1, height: 1, mipmaps: [{ width: 1, height: 1 }], mipmapCount: 3 })] },
      'one': { chunks: [JSON.stringify({ data: [1], width: 1, height: 1, mipmaps: [], mipmapCount: 1, minFilter: 1005, wrapT: 1001 })] },
      'nothing': { chunks: ['{}'] },
    },
    must: ['onLoad', 'srgb'],
    run: async (env) => {
      const L = makeDataLoader(env);
      const loader = new L(env.manager());
      loader.setPath('').setRequestHeader({ A: 'b' }).setWithCredentials(true).setPriority('low').setCache('no-cache');
      for (const u of ['image', 'data', 'mips', 'one', 'nothing']) {
        const t = loader.load(u, env.cb(`onLoad.${u}`), env.cb('onProgress'), env.cb('onError'));
        env.log.push(['returned', u, d(t), t.version]);
      }
      await env.wait(30);
    },
  },
  'a failing parse goes to onError, or to console.error without one; HTTP errors skip parse': {
    routes: { 'throws': { chunks: ['{"throw":"bad file"}'] }, 'ok': { chunks: ['{"width":1,"height":1,"data":[1]}'] }, 'missing': { status: 404 } },
    must: ['bad file', 'HttpError'],
    run: async (env) => {
      const loader = new (makeDataLoader(env))(env.manager());
      loader.load('throws', env.cb('onLoad'), undefined, env.cb('onError'));
      loader.load('throws', env.cb('onLoad2'));
      loader.load('missing', env.cb('onLoad3'), undefined, env.cb('onError3'));
      await env.wait(30);
    },
  },
  'createDataTexture parses synchronously; a missing url / parse is a plain error': {
    must: ['createDataTexture', 'parse'],
    run: (env) => {
      const loader = new (makeDataLoader(env))(env.manager());
      const bytes = new TextEncoder().encode('{"width":2,"height":1,"data":[9,9],"format":1023}');
      env.log.push(['createDataTexture', d(loader.createDataTexture(bytes.buffer))]);
      try { loader.createDataTexture(new TextEncoder().encode('{"throw":"sync"}').buffer); } catch (e) { env.log.push(['parse', d(e)]); }
      env.log.push(['base parse', new env.lib.DataTextureLoader().parse()]);
      try { new env.lib.DataTextureLoader().createDataTexture(new ArrayBuffer(0)); } catch (e) { env.log.push(['createDataTexture', d(e)]); }
    },
  },
});

/** A DataTextureLoader subclass whose `parse` reads the file as JSON (and can fail on request). */
function makeDataLoader(env: Env): new (m?: unknown) => any {
  return class extends env.lib.DataTextureLoader {
    parse(buffer: ArrayBuffer) {
      env.log.push(['parse', buffer.byteLength]);
      const o = JSON.parse(new TextDecoder().decode(buffer));
      if (o.throw) throw new Error(o.throw);
      if (o.data) o.data = Uint8Array.from(o.data);
      if (o.image?.data) o.image.data = Uint8Array.from(o.image.data);
      return o;
    }
  } as never;
}

scenarios('CompressedTextureLoader', {
  'single file, six files, cube map in one file': {
    routes: {
      'single': { chunks: [JSON.stringify({ width: 4, height: 4, format: 33776, mipmaps: [{ width: 4, height: 4 }, { width: 2, height: 2 }], mipmapCount: 2, isCubemap: false })] },
      'one': { chunks: [JSON.stringify({ width: 4, height: 4, format: 33776, mipmaps: [{ width: 4, height: 4 }], mipmapCount: 1, isCubemap: false })] },
      'cube': { chunks: [JSON.stringify({ width: 8, height: 8, format: 33777, mipmaps: Array.from({ length: 12 }, (_, i) => ({ width: 8 >> (i % 2), height: 8 >> (i % 2), i })), mipmapCount: 2, isCubemap: true })] },
      'cube1': { chunks: [JSON.stringify({ width: 8, height: 8, format: 33777, mipmaps: Array.from({ length: 6 }, (_, i) => ({ i })), mipmapCount: 1, isCubemap: true })] },
      'face': { chunks: [JSON.stringify({ width: 2, height: 2, format: 33778, mipmaps: [{ width: 2, height: 2 }], mipmapCount: 1, isCubemap: false })] },
    },
    must: ['33776', '33777', 'onLoad.cube', 'onLoad.faces'],
    run: async (env) => {
      const L = makeCompressedLoader(env);
      const loader = new L(env.manager());
      loader.setPath('').setRequestHeader({ A: 'b' }).setWithCredentials(true).setPriority('high').setCache('reload');
      for (const u of ['single', 'one', 'cube', 'cube1']) {
        const t = loader.load(u, env.cb(`onLoad.${u}`), env.cb('onProgress'), env.cb('onError'));
        env.log.push(['returned', u, d(t)]);
      }
      loader.load(['face', 'face', 'face', 'face', 'face', 'face'], env.cb('onLoad.faces'));
      await env.wait(40);
    },
  },
  'fewer than six faces never complete; errors reach onError': {
    routes: { 'face': { chunks: ['{"width":2,"height":2,"format":1,"mipmaps":[],"mipmapCount":2}'] }, 'bad': { status: 404 } },
    must: ['onError', 'parse'],
    run: async (env) => {
      const loader = new (makeCompressedLoader(env))(env.manager());
      loader.load(['face', 'face', 'face'], env.cb('onLoad.short'));
      loader.load('bad', env.cb('onLoad.bad'), undefined, env.cb('onError'));
      loader.load(['face', 'bad', 'face', 'face', 'face', 'face'], env.cb('onLoad.mixed'), undefined, env.cb('onError2'));
      await env.wait(30);
    },
  },
});

/** A CompressedTextureLoader subclass whose `parse( buffer, loadMipmaps )` reads the file as JSON. */
function makeCompressedLoader(env: Env): new (m?: unknown) => any {
  return class extends env.lib.CompressedTextureLoader {
    parse(buffer: ArrayBuffer, loadMipmaps: boolean) {
      env.log.push(['parse', buffer.byteLength, loadMipmaps]);
      return JSON.parse(new TextDecoder().decode(buffer));
    }
  } as never;
}

// ---------------------------------------------------------------- AnimationLoader, AudioLoader, AudioContext

const CLIPS = [
  { name: 'run', duration: 1, tracks: [{ name: '.position', times: [0, 1], values: [0, 0, 0, 1, 2, 3], type: 'vector' }, { name: '.scale', times: [0, 1], values: [1, 1, 1, 2, 2, 2], type: 'vector', interpolation: 2301 }], blendMode: 2501 },
  { name: 'idle', duration: -1, tracks: [{ name: '.opacity', times: [0, 0.5], values: [0, 1], type: 'number' }] },
];

scenarios('AnimationLoader', {
  'parses clips from a JSON file; parse() works on its own': {
    routes: { 'clips.json': { chunks: [JSON.stringify(CLIPS.slice(0, 1))] }, 'two.json': { chunks: [JSON.stringify(CLIPS)] }, 'empty.json': { chunks: ['[]'] } },
    must: ['run', 'idle', 'mgr.onLoad'],
    run: (env) => {
      const loader = new env.lib.AnimationLoader(env.manager());
      loader.setPath('').setRequestHeader({ A: 'b' }).setWithCredentials(true).setPriority('high').setCache('reload');
      for (const u of ['clips.json', 'two.json', 'empty.json']) env.log.push(['ret', loader.load(u, env.cb(`onLoad.${u}`), env.cb('onProgress'), env.cb('onError'))]);
      env.log.push(['parse', d(loader.parse(CLIPS)), d(loader.parse([]))]);
    },
  },
  'invalid JSON, a throwing onLoad and HTTP errors; manager.itemError is called by the loader itself': {
    routes: { 'bad.json': { chunks: ['{nope'] }, 'notarray.json': { chunks: ['{"length":1}'] }, 'two.json': { chunks: [JSON.stringify(CLIPS)] }, 'missing': { status: 404 } },
    must: ['SyntaxError', 'mgr.onError', 'HttpError'],
    run: async (env) => {
      const m = env.manager();
      const loader = new env.lib.AnimationLoader(m);
      loader.load('bad.json', env.cb('onLoad'), undefined, env.cb('onError'));
      loader.load('bad.json', env.cb('onLoad'));
      loader.load('notarray.json', env.cb('onLoad2'), undefined, env.cb('onError2'));
      loader.load('two.json', () => { throw new Error('user onLoad'); }, undefined, env.cb('onError3'));
      loader.load('missing', env.cb('onLoad4'), undefined, env.cb('onError4'));
      await env.wait(30);
    },
  },
});

scenarios('AudioContext', {
  'getContext creates one context lazily from window.AudioContext, falls back to webkitAudioContext; setContext overrides': {
    must: ['standard', 'webkit'],
    run: ({ lib, log }) => {
      const A = lib.AudioContext;
      A.setContext(undefined);
      try { A.getContext(); } catch (e) { log.push(['no window', d(e)]); }
      class Standard { kind = 'standard'; }
      class Webkit { kind = 'webkit'; }
      vi.stubGlobal('window', { AudioContext: Standard, webkitAudioContext: Webkit });
      const a = A.getContext();
      log.push(['standard', a.kind, a === A.getContext()]);
      const mine = { kind: 'mine' };
      A.setContext(mine);
      log.push(['set', A.getContext() === mine]);
      A.setContext(undefined);
      vi.stubGlobal('window', { webkitAudioContext: Webkit });
      log.push(['webkit', A.getContext().kind]);
      A.setContext(undefined);
      vi.stubGlobal('window', {});
      try { A.getContext(); } catch (e) { log.push(['neither', d(e)]); }
      A.setContext(undefined);
    },
  },
});

scenarios('AudioLoader', {
  'decodes through the context; the decode counts as a manager item': {
    routes: { 'a.mp3': { chunks: [Uint8Array.of(1, 2, 3), Uint8Array.of(4, 5)] }, 'bad.mp3': { chunks: [Uint8Array.of(255, 1)] }, 'missing.mp3': { status: 404 } },
    must: ['a.mp3#decode', 'Unable to decode', 'decode 5 ok'],
    run: async (env) => {
      const ctx = new FakeAudioContext();
      env.lib.AudioContext.setContext(ctx);
      const loader = new env.lib.AudioLoader(env.manager());
      loader.setPath('').setRequestHeader({ A: 'b' }).setWithCredentials(true).setPriority('high').setCache('reload');
      env.log.push(['ret', loader.load('a.mp3', env.cb('onLoad'), env.cb('onProgress'), env.cb('onError'))]);
      loader.load('bad.mp3', env.cb('onLoad2'), undefined, env.cb('onError2'));
      loader.load('bad.mp3', env.cb('onLoad3')); // no onError: console.error
      loader.load('missing.mp3', env.cb('onLoad4'), undefined, env.cb('onError4'));
      await env.wait(30);
      env.log.push(['ctx', ctx.log]);
      env.lib.AudioContext.setContext(undefined);
    },
  },
  'the cached file is copied, so it can be decoded more than once': {
    routes: { 'a.mp3': { chunks: [Uint8Array.of(7, 7, 7)] } },
    must: ['decode 3 ok'],
    run: async (env) => {
      const ctx = new FakeAudioContext();
      env.lib.AudioContext.setContext(ctx);
      env.lib.Cache.enabled = true;
      const loader = new env.lib.AudioLoader(env.manager());
      loader.load('a.mp3', env.cb('first'));
      await env.wait(30);
      loader.load('a.mp3', env.cb('second'));
      await env.wait(30);
      env.log.push(['ctx', ctx.log, d(env.lib.Cache.files['file:a.mp3'])]);
      env.lib.AudioContext.setContext(undefined);
    },
  },
  'an unavailable context is an error; a throwing onLoad is caught by the decode promise': {
    routes: { 'a.mp3': { chunks: [Uint8Array.of(1)] } },
    must: ['window is not defined', 'in onLoad'],
    run: async (env) => {
      env.lib.AudioContext.setContext(undefined);
      new env.lib.AudioLoader(env.manager()).load('a.mp3', env.cb('onLoad'), undefined, env.cb('onError'));
      await env.wait(20);
      env.lib.AudioContext.setContext(new FakeAudioContext());
      new env.lib.AudioLoader(env.manager()).load('a.mp3', () => { throw new Error('in onLoad'); }, undefined, env.cb('onError2'));
      await env.wait(20);
      env.lib.AudioContext.setContext(undefined);
    },
  },
});

// ---------------------------------------------------------------- run, then check coverage

describe('loader behaviour differential', () => {
  // Installed only now, after the surface tests, because the wrappers change function arities.
  beforeAll(() => { instrument(REAL, called.real); instrument(LOCUS, called.mine); });
  afterAll(() => { for (const restore of restores) restore(); });

  registerScenarios();

  describe('every public prototype member of three\'s loaders is exercised by the scenarios', () => {
    for (const cls of CLASSES) {
      it(`${cls}: every member was called, on both implementations`, () => {
        const real = [...called.real].filter((t) => t.startsWith(`${cls}.`)).map((t) => t.slice(cls.length + 1));
        const mine = [...called.mine].filter((t) => t.startsWith(`${cls}.`)).map((t) => t.slice(cls.length + 1));
        coverage(cls, real);
        expect(mine.sort()).toEqual(real.sort());
      });
    }

    it('static members of LoaderUtils and AudioContext, and the members of Cache, exist on both sides (all are called by the scenarios above)', () => {
      for (const name of ['LoaderUtils', 'AudioContext'] as const) {
        const statics = (o: object) => Object.getOwnPropertyNames(o).filter((k) => !['length', 'name', 'prototype'].includes(k)).sort();
        expect(statics((LOCUS as any)[name])).toEqual(statics((REAL as any)[name]));
      }
      expect(Object.keys(LOCUS.Cache).sort()).toEqual(Object.keys(REAL.Cache).sort());
    });
  });
});
