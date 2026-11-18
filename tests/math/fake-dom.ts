// Minimal DOM fakes (image, canvas, bitmap, image data, video, video frame, document) so three's DOM-dependent texture paths run in node.
// Every fake records what was done to it as plain own properties, so a differential test can compare the traces of two implementations.
import { vi } from 'vitest';

export class FakeImageData {
  data: Uint8ClampedArray;
  constructor(readonly width: number, readonly height: number) {
    this.data = new Uint8ClampedArray(width * height * 4).map((_, i) => (i * 37 + width * 5 + height) % 256);
  }
}

export class FakeHTMLImageElement {
  constructor(public src: string, public width: number, public height: number) {}
}

export class FakeImageBitmap {
  constructor(readonly width: number, readonly height: number) {}
}

class FakeContext2D {
  constructor(private readonly canvas: FakeHTMLCanvasElement) {}
  drawImage(image: { constructor: { name: string } }, ...rest: number[]): void { this.canvas.log.push(`draw:${image.constructor.name}:${rest.join(',')}`); }
  putImageData(image: FakeImageData, x: number, y: number): void {
    this.canvas.log.push(`put:${x},${y}:${image.width}x${image.height}:${image.data.reduce((a, b) => (a * 31 + b) % 1000003, 7)}`);
  }
  getImageData(x: number, y: number, w: number, h: number): FakeImageData {
    this.canvas.log.push(`get:${x},${y},${w},${h}`);
    return new FakeImageData(w, h);
  }
}

export class FakeHTMLCanvasElement {
  width = 300;
  height = 150;
  log: string[] = [];
  style: Record<string, string> = {};
  getContext(kind: string): FakeContext2D { this.log.push(`ctx:${kind}`); return new FakeContext2D(this); }
  toDataURL(type?: string): string { return `data:${type};canvas=${this.width}x${this.height};${this.log.join('|')}`; }
}

/** A video element without requestVideoFrameCallback (older browsers): textures poll `readyState` through update(). */
export class FakeHTMLVideoElement {
  videoWidth = 0;
  videoHeight = 0;
  readyState = 0;
  HAVE_CURRENT_DATA = 2;
  cancelled: number[] = [];
  nextId = 0;
  callbacks: Array<[number, () => void]> = [];
  cancelVideoFrameCallback(id: number): void {
    this.cancelled.push(id);
    this.callbacks = this.callbacks.filter(([i]) => i !== id);
  }
}

/** A video element that supports requestVideoFrameCallback; `fire` plays one decoded frame. */
export class FakeRVFCVideoElement extends FakeHTMLVideoElement {
  requestVideoFrameCallback(callback: () => void): number {
    this.callbacks.push([++this.nextId, callback]);
    return this.nextId;
  }
  fire(): void {
    const due = this.callbacks;
    this.callbacks = [];
    for (const [, callback] of due) callback();
  }
}

export class FakeVideoFrame {
  constructor(readonly displayWidth: number, readonly displayHeight: number) {}
}

/** Parent node of an HTMLTexture element exposing the experimental paint hooks. */
export class FakePaintParent {
  onpaint: (() => void) | null = null;
  painted = 0;
  requestPaint(): void { this.painted++; }
  paint(): void { this.onpaint?.(); }
}

/** Every `img` element created through the fake `document` since the last `takeImages()`, in creation order. */
const createdImages: FakeLoadingImage[] = [];
export const takeImages = (): FakeLoadingImage[] => createdImages.splice(0);

type ImageListener = (this: FakeLoadingImage, event: { type: string; target: FakeLoadingImage }) => void;

/**
 * An `img` element for the image loaders: assigning `src` schedules a `load` or `error` event on a timer (`broken` in the URL fails, `slow` delays it)
 * and `complete` flips when it fires. Listeners are called with the element as `this`, like a browser.
 */
export class FakeLoadingImage {
  #src = '';
  crossOrigin: string | null = null;
  fetchPriority = '';
  complete = false;
  log: string[] = [];
  listeners: Record<string, ImageListener[]> = { load: [], error: [] };
  constructor() { createdImages.push(this); }
  get src(): string { return this.#src; }
  set src(value: string) {
    this.#src = value;
    this.log.push(`src=${value}`);
    setTimeout(() => this.fire(value.includes('broken') ? 'error' : 'load'), value.includes('slow') ? 6 : 0);
  }
  addEventListener(type: string, listener: ImageListener, useCapture: boolean): void {
    this.log.push(`add:${type}:${useCapture}`);
    this.listeners[type]!.push(listener);
  }
  removeEventListener(type: string, listener: ImageListener, useCapture: boolean): void {
    this.log.push(`remove:${type}:${useCapture}`);
    this.listeners[type] = this.listeners[type]!.filter((l) => l !== listener);
  }
  /** Fires `type` now, to every listener registered at this moment (a browser snapshots the list too). */
  fire(type: 'load' | 'error'): void {
    this.complete = true;
    const event = { type, target: this };
    for (const listener of [...this.listeners[type]!]) listener.call(this, event);
  }
}

const GLOBALS = {
  HTMLImageElement: FakeHTMLImageElement,
  HTMLCanvasElement: FakeHTMLCanvasElement,
  ImageBitmap: FakeImageBitmap,
  ImageData: FakeImageData,
  HTMLVideoElement: FakeHTMLVideoElement,
  VideoFrame: FakeVideoFrame,
  document: { createElement: (name: string) => (name === 'canvas' ? new FakeHTMLCanvasElement() : { tagName: name }), createElementNS: (_ns: string, name: string) => (name === 'canvas' ? new FakeHTMLCanvasElement() : name === 'img' ? new FakeLoadingImage() : { tagName: name }) },
};

/** Makes the fakes the global DOM classes (three checks `typeof HTMLImageElement` etc. at call time). */
export function installFakeDom(): void {
  for (const [name, value] of Object.entries(GLOBALS)) vi.stubGlobal(name, value);
}

/** Restores node's DOM-less globals, to exercise the `typeof ... === 'undefined'` branches. */
export function uninstallFakeDom(): void {
  vi.unstubAllGlobals();
}

/** Every kind of image a texture can hold; the index is what number-only fixture data refers to. */
export const DOM_KINDS = [
  'null', 'plain', 'plain3', 'data8', 'dataf', 'data16', 'empty', 'image', 'imageData64', 'canvas', 'bitmap', 'imagedata',
  'video', 'videoLegacy', 'videoReady', 'frame', 'cubeImages', 'cubeData',
] as const;
export type DomKind = (typeof DOM_KINDS)[number];

/** Builds a fresh image of `kind` with size `w` x `h`. */
export function makeDom(kind: DomKind, w: number, h: number): unknown {
  switch (kind) {
    case 'null': return null;
    case 'plain': return { width: w, height: h };
    case 'plain3': return { width: w, height: h, depth: (w + h) % 4 };
    case 'data8': return { data: Uint8Array.from({ length: w * h }, (_, i) => (i * 11) % 256), width: w, height: h };
    case 'dataf': return { data: Float32Array.from({ length: w * h }, (_, i) => (i % 5 === 0 ? NaN : i * 0.25 - 1)), width: w, height: h };
    case 'data16': return { data: Uint16Array.from({ length: w * h }, (_, i) => i * 997), width: w, height: h, depth: 1 };
    case 'empty': return {};
    case 'image': return new FakeHTMLImageElement(`http://example.invalid/${w}x${h}.png`, w, h);
    case 'imageData64': return new FakeHTMLImageElement(`DATA:image/png;base64,${w}${h}`, w, h);
    case 'canvas': { const c = new FakeHTMLCanvasElement(); c.width = w; c.height = h; return c; }
    case 'bitmap': return new FakeImageBitmap(w, h);
    case 'imagedata': return new FakeImageData(w, h);
    case 'video': { const v = new FakeRVFCVideoElement(); v.videoWidth = w; v.videoHeight = h; return v; }
    case 'videoLegacy': { const v = new FakeHTMLVideoElement(); v.videoWidth = w; v.videoHeight = h; return v; }
    case 'videoReady': { const v = new FakeHTMLVideoElement(); v.videoWidth = w; v.videoHeight = h; v.readyState = w % 2 ? 2 : 1; return v; }
    case 'frame': return new FakeVideoFrame(w, h);
    case 'cubeImages': return Array.from({ length: 6 }, (_, i) => makeDom(i % 2 ? 'image' : 'canvas', w + i, h));
    case 'cubeData': return Array.from({ length: 6 }, (_, i) => (i % 2 ? { isDataTexture: true, image: makeDom('data8', w, h) } : makeDom('data16', w, h)));
  }
}

// ---------------------------------------------------------------- fake network
// A deterministic `fetch` / `Request` / `Headers` / `Response` / `ProgressEvent` / `DOMParser` / `createImageBitmap` set for the loader tests.
// Streams are node's own ReadableStream, but chunk delivery is driven by the route table and explicit hooks, never by wall-clock timing.

const encoder = new TextEncoder();
const bytesOf = (chunk: string | Uint8Array): Uint8Array => (typeof chunk === 'string' ? encoder.encode(chunk) : chunk);

export class FakeProgressEvent {
  readonly lengthComputable: boolean;
  readonly loaded: number;
  readonly total: number;
  constructor(readonly type: string, init: { lengthComputable?: boolean; loaded?: number; total?: number } = {}) {
    this.lengthComputable = init.lengthComputable ?? false;
    this.loaded = init.loaded ?? 0;
    this.total = init.total ?? 0;
  }
}

export class FakeHeaders {
  readonly entries: Array<[string, string]>;
  constructor(init: Record<string, string> = {}) { this.entries = Object.entries(init).map(([k, v]) => [k.toLowerCase(), String(v)]); }
  get(name: string): string | null { return this.entries.find(([k]) => k === name.toLowerCase())?.[1] ?? null; }
}

export class FakeRequest {
  readonly url: string;
  readonly headers: FakeHeaders;
  readonly credentials: string | undefined;
  readonly priority: string | undefined;
  readonly cache: string | undefined;
  readonly signal: AbortSignal | undefined;
  constructor(url: string, init: { headers?: FakeHeaders; credentials?: string; priority?: string; cache?: string; signal?: AbortSignal } = {}) {
    this.url = url;
    this.headers = init.headers ?? new FakeHeaders();
    this.credentials = init.credentials;
    this.priority = init.priority;
    this.cache = init.cache;
    this.signal = init.signal;
  }
}

/** A response over either a ReadableStream (what `new Response(stream)` makes) or plain byte chunks (a body-less / stream-less browser). */
export class FakeResponse {
  readonly body: ReadableStream<Uint8Array> | undefined;
  readonly status: number;
  readonly statusText: string;
  readonly url: string;
  readonly headers: FakeHeaders;
  #chunks: Uint8Array[] | undefined;
  constructor(source?: ReadableStream<Uint8Array> | Uint8Array[], init: { status?: number; statusText?: string; url?: string; headers?: Record<string, string> } = {}) {
    this.status = init.status ?? 200;
    this.statusText = init.statusText ?? '';
    this.url = init.url ?? '';
    this.headers = new FakeHeaders(init.headers);
    if (typeof ReadableStream !== 'undefined' && source instanceof ReadableStream) this.body = source; else this.#chunks = (source as Uint8Array[] | undefined) ?? [];
  }
  async #bytes(): Promise<Uint8Array> {
    const parts: Uint8Array[] = [];
    if (this.#chunks) parts.push(...this.#chunks);
    else {
      const reader = this.body!.getReader();
      for (;;) { const { done, value } = await reader.read(); if (done) break; parts.push(value); }
    }
    const out = new Uint8Array(parts.reduce((n, p) => n + p.byteLength, 0));
    let at = 0;
    for (const p of parts) { out.set(p, at); at += p.byteLength; }
    return out;
  }
  async arrayBuffer(): Promise<ArrayBuffer> { return (await this.#bytes()).slice().buffer; }
  async text(): Promise<string> { return new TextDecoder().decode(await this.#bytes()); }
  async json(): Promise<unknown> { return JSON.parse(await this.text()); }
  async blob(): Promise<Blob> { return new Blob([(await this.#bytes()) as Uint8Array<ArrayBuffer>]); }
}

/** What the fake server answers for one URL. */
export interface FakeRoute {
  status?: number;
  statusText?: string;
  headers?: Record<string, string>;
  /** Body chunks (text is UTF-8 encoded), delivered one per read. */
  chunks?: Array<string | Uint8Array>;
  /** False: the response has no `body` (an Alipay-like browser), so it is read whole. */
  hasBody?: boolean;
  /** `fetch` rejects with a TypeError of this message instead of answering. */
  networkError?: string;
  /** Macrotask turns before the headers arrive (lets a test abort or join a request while it is in flight). */
  delay?: number;
  /** Macrotask turns before each chunk. */
  chunkDelay?: number;
  /** The body stream errors with this message instead of delivering chunk number `index`. */
  streamErrorAt?: { index: number; message: string };
}

/** Resolves after a real `n` ms timer. */
export const turn = (n: number): Promise<void> => new Promise<void>((resolve) => setTimeout(resolve, n));

// Scenarios run on vitest's fake clock: every timer (fake network delays, image load events, `env.wait`) fires in due-time order as
// `runOnFakeClock` advances to the next one, so the recorded sequence depends on the declared delays only, never on machine load.
const SETTLE_MS = 50; // virtual ms after the scenario body for late timers (the old real-time settle was 12 x 2 ms)
const MAX_TIMER_STEPS = 100_000;

/**
 * Awaits `work` while advancing the fake clock timer by timer; throws if the scenario spins without finishing (a hung scenario).
 * An error thrown by a timer callback is passed to `onUncaught` (a real timer would raise `uncaughtException`).
 */
export async function runOnFakeClock(work: void | Promise<void>, onUncaught: (e: unknown) => void): Promise<void> {
  let finished = false;
  const done = Promise.resolve(work).finally(() => { finished = true; });
  for (let steps = 0; !finished; steps++) {
    if (steps > MAX_TIMER_STEPS) throw new Error('scenario did not finish on the fake clock');
    try { await vi.advanceTimersToNextTimerAsync(); } catch (e) { onUncaught(e); }
  }
  await done;
}

/** Lets late timers (up to `SETTLE_MS` virtual ms) fire after a scenario body; timer errors go to `onUncaught`. */
export async function settleFakeClock(onUncaught: (e: unknown) => void): Promise<void> {
  for (let ms = 0; ms < SETTLE_MS; ms++) { try { await vi.advanceTimersByTimeAsync(1); } catch (e) { onUncaught(e); } }
}

const abortError = () => new DOMException('This operation was aborted', 'AbortError');

/** Scripted network: records every request and answers from `routes` (unknown URLs answer 404). */
export class FakeNet {
  readonly log: string[] = [];
  readonly responses: FakeResponse[] = [];
  /** Called after chunk `index` of `url` was handed to the reader. */
  onChunk: ((url: string, index: number) => void) | undefined;
  constructor(readonly routes: Record<string, FakeRoute>) {}

  readonly fetch = async (input: FakeRequest | string, init?: { headers?: Record<string, string>; credentials?: string; priority?: string; cache?: string; signal?: AbortSignal }): Promise<FakeResponse> => {
    const url = typeof input === 'string' ? input : input.url;
    const options = typeof input === 'string' ? init ?? {} : input;
    const headers = options.headers instanceof FakeHeaders ? options.headers.entries : Object.entries((options.headers as Record<string, string> | undefined) ?? {});
    const signal = options.signal;
    this.log.push(`fetch ${url} ${JSON.stringify({ kind: typeof input === 'string' ? 'url' : 'request', credentials: options.credentials, priority: options.priority, cache: options.cache, headers })}`);
    const route = this.routes[url] ?? { status: 404, statusText: 'Not Found' };
    if (signal?.aborted) throw abortError();
    await new Promise<void>((resolve, reject) => {
      signal?.addEventListener('abort', () => reject(abortError()), { once: true });
      void turn(route.delay ?? 0).then(resolve);
    });
    if (route.networkError !== undefined) throw new TypeError(route.networkError);
    const chunks = (route.chunks ?? []).map(bytesOf);
    const responseInit = { status: route.status, statusText: route.statusText, url, headers: route.headers };
    let response: FakeResponse;
    if (route.hasBody === false || typeof ReadableStream === 'undefined') response = new FakeResponse(chunks, responseInit);
    else {
      let index = 0;
      response = new FakeResponse(new ReadableStream<Uint8Array>({
        pull: async (controller) => {
          await turn(route.chunkDelay ?? 0);
          if (signal?.aborted) return controller.error(abortError());
          if (route.streamErrorAt?.index === index) return controller.error(new TypeError(route.streamErrorAt.message));
          if (index >= chunks.length) return controller.close();
          const at = index++;
          controller.enqueue(chunks[at]!);
          this.onChunk?.(url, at);
        },
      }), responseInit);
    }
    this.responses.push(response);
    return response;
  };

  /** A fake `createImageBitmap`: the bitmap is as wide as the blob has bytes; an empty blob is rejected. */
  readonly createImageBitmap = async (blob: Blob, options?: unknown): Promise<FakeImageBitmap> => {
    this.log.push(`createImageBitmap ${blob.size} ${JSON.stringify(options)}`);
    if (blob.size === 0) throw new Error('The source image could not be decoded.');
    return new FakeImageBitmap(blob.size, 1);
  };
}

/** A fake `DOMParser` that records what it was asked to parse instead of building a document. */
export class FakeDOMParser {
  parseFromString(text: string, mimeType: string): { parsed: string; mimeType: string } { return { parsed: text, mimeType }; }
}

/** A number as the audio logs print it (keeps -0 and NaN apart from 0). */
const audioNum = (v: unknown): string => (typeof v === 'number' ? (Object.is(v, -0) ? '-0' : String(v)) : typeof v === 'object' && v !== null ? `#${(v as { id?: string }).id ?? (v as { constructor: { name: string } }).constructor.name}` : typeof v === 'function' ? 'fn' : String(v));

/** A recording AudioParam: every write and every scheduled call goes into the owning context's log. */
export class FakeAudioParam {
  #value: number;
  constructor(private readonly ctx: FakeAudioContext, readonly id: string, value: number) { this.#value = value; }
  get value(): number { return this.#value; }
  set value(v: number) { this.ctx.log.push(`${this.id}.value=${audioNum(v)}`); this.#value = v; }
  setTargetAtTime(target: number, startTime: number, timeConstant: number): void { this.ctx.log.push(`${this.id}.setTargetAtTime(${audioNum(target)},${audioNum(startTime)},${audioNum(timeConstant)})`); }
  linearRampToValueAtTime(value: number, endTime: number): void { this.ctx.log.push(`${this.id}.linearRamp(${audioNum(value)},${audioNum(endTime)})`); }
}

/** The state a fake node starts with and the AudioParams it owns, per node kind (the WebAudio defaults three reads back). */
const FAKE_NODE_KINDS = {
  destination: { props: {}, params: {} },
  gain: { props: {}, params: { gain: 1 } },
  panner: {
    props: { panningModel: 'equalpower', distanceModel: 'inverse', refDistance: 1, maxDistance: 10000, rolloffFactor: 1, coneInnerAngle: 360, coneOuterAngle: 360, coneOuterGain: 0 },
    params: { positionX: 0, positionY: 0, positionZ: 0, orientationX: 1, orientationY: 0, orientationZ: 0 },
  },
  analyser: { props: { fftSize: 2048 }, params: {} },
  source: { props: { buffer: null, loop: false, loopStart: 0, loopEnd: 0, onended: null }, params: { detune: 0, playbackRate: 1 } },
  media: { props: {}, params: {} },
  stream: { props: {}, params: {} },
  filter: { props: { type: 'lowpass' }, params: { frequency: 350 } },
} as const;

/** The methods of a fake node: `[ name ]`: logged call (arguments printed), with the return value for the ones that have one. */
const FAKE_NODE_METHODS: Record<string, readonly string[]> = {
  destination: [], gain: [], panner: ['setPosition', 'setOrientation'], analyser: [], source: ['start', 'stop'], media: [], stream: [], filter: [],
};

/**
 * A recording AudioNode: property writes, connects, disconnects and method calls go into the context's log. A Proxy logs the writes,
 * so reads of unset properties see the WebAudio defaults of FAKE_NODE_KINDS and the object stays plain data (`id`, `kind`).
 */
export class FakeAudioNode {
  readonly id: string;
  constructor(readonly ctx: FakeAudioContext, readonly kind: keyof typeof FAKE_NODE_KINDS, legacy: boolean) {
    this.id = `n${ctx.nodes++}`;
    const spec = FAKE_NODE_KINDS[kind];
    Object.assign(this, spec.props);
    for (const [name, value] of Object.entries(spec.params)) {
      // a legacy panner has no AudioParams (three then calls setPosition / setOrientation)
      if (!(legacy && kind === 'panner')) Object.defineProperty(this, name, { value: new FakeAudioParam(ctx, `${this.id}.${name}`, value), enumerable: true });
    }
    if (kind !== 'destination') ctx.log.push(`create ${kind} ${this.id}${legacy ? ' legacy' : ''}`);
    const methods = kind === 'panner' && !legacy ? [] : FAKE_NODE_METHODS[kind]!;
    for (const m of methods) {
      Object.defineProperty(this, m, { enumerable: false, value: (...args: unknown[]) => { ctx.log.push(`${this.id}.${m}(${args.map(audioNum).join(',')})`); } });
    }
    return new Proxy(this, {
      set: (target, key, value) => {
        if (typeof key === 'string' && key !== 'ctx') ctx.log.push(`${target.id}.${key}=${audioNum(value)}`);
        (target as unknown as Record<string | symbol, unknown>)[key] = value;
        return true;
      },
    });
  }
  connect(destination: FakeAudioNode): FakeAudioNode { this.ctx.log.push(`${this.id}.connect(${audioNum(destination)})`); return destination; }
  disconnect(destination?: FakeAudioNode): void { this.ctx.log.push(`${this.id}.disconnect(${destination === undefined ? '' : audioNum(destination)})`); }
  /** AnalyserNode.frequencyBinCount */
  get frequencyBinCount(): number { return (this as unknown as { fftSize: number }).fftSize / 2; }
  /** AnalyserNode.getByteFrequencyData: fills the array with a pattern that depends on the context's time, so averages differ between calls. */
  getByteFrequencyData(array: Uint8Array): void {
    this.ctx.log.push(`${this.id}.getByteFrequencyData(${array.length})`);
    for (let i = 0; i < array.length; i++) array[i] = (i * 37 + this.ctx.calls++ * 11 + array.length) % 256;
  }
}

/** The fake listener: AudioParams (modern, `legacy: false`) or setPosition / setOrientation only (legacy). */
class FakeAudioListener {
  [param: string]: unknown;
  constructor(ctx: FakeAudioContext, legacy: boolean) {
    if (legacy) {
      this.setPosition = (...a: number[]) => { ctx.log.push(`listener.setPosition(${a.map(audioNum).join(',')})`); };
      this.setOrientation = (...a: number[]) => { ctx.log.push(`listener.setOrientation(${a.map(audioNum).join(',')})`); };
      return;
    }
    for (const [name, value] of Object.entries({ positionX: 0, positionY: 0, positionZ: 0, forwardX: 0, forwardY: 0, forwardZ: -1, upX: 0, upY: 1, upZ: 0 })) this[name] = new FakeAudioParam(ctx, `listener.${name}`, value);
  }
}

/** How a FakeAudioContext's listener and panners are shaped. */
export interface FakeAudioOptions { legacyListener?: boolean; legacyPanner?: boolean }

/**
 * A fake `AudioContext` for the audio classes and AudioLoader. Decoding a buffer whose first byte is 255 fails; every other buffer decodes
 * to an object naming its length (the input is detached like a real one). Every created node, connection, param write and scheduled call
 * is appended to `log`, so two implementations can be compared by their logs. Time only moves through `advance`.
 */
export class FakeAudioContext {
  readonly log: string[] = [];
  currentTime = 0;
  /** Ids handed out to nodes, and a counter that varies analyser data. */
  nodes = 0;
  calls = 0;
  readonly destination: FakeAudioNode;
  readonly listener: FakeAudioListener;
  constructor(private readonly options: FakeAudioOptions = {}) {
    this.destination = new FakeAudioNode(this, 'destination', false);
    this.listener = new FakeAudioListener(this, options.legacyListener === true);
  }
  advance(dt: number): void { this.currentTime += dt; this.log.push(`advance ${audioNum(dt)} -> ${audioNum(this.currentTime)}`); }
  createGain(): FakeAudioNode { return new FakeAudioNode(this, 'gain', false); }
  createPanner(): FakeAudioNode { return new FakeAudioNode(this, 'panner', this.options.legacyPanner === true); }
  createAnalyser(): FakeAudioNode { return new FakeAudioNode(this, 'analyser', false); }
  createBufferSource(): FakeAudioNode { return new FakeAudioNode(this, 'source', false); }
  createBiquadFilter(): FakeAudioNode { return new FakeAudioNode(this, 'filter', false); }
  createMediaElementSource(element: unknown): FakeAudioNode { this.log.push(`mediaElement ${audioNum(element)}`); return new FakeAudioNode(this, 'media', false); }
  createMediaStreamSource(stream: unknown): FakeAudioNode { this.log.push(`mediaStream ${audioNum(stream)}`); return new FakeAudioNode(this, 'stream', false); }
  decodeAudioData(data: ArrayBuffer, success?: (b: unknown) => void, failure?: (e: unknown) => void): Promise<unknown> {
    const length = data.byteLength;
    const bad = new Uint8Array(data)[0] === 255;
    this.log.push(`decode ${length} ${bad ? 'bad' : 'ok'}`);
    (data as ArrayBuffer & { transfer?: () => ArrayBuffer }).transfer?.();
    return new Promise((resolve, reject) => {
      setTimeout(() => {
        if (bad) { const e = new Error('Unable to decode audio data'); failure?.(e); reject(e); }
        else { const b = { duration: length / 10, length }; success?.(b); resolve(b); }
      }, 1);
    });
  }
}

/** Installs `net` and the other loader-related globals. `streams: false` leaves ReadableStream undefined, `abortAny: false` removes `AbortSignal.any`, `bitmaps: false` removes createImageBitmap. */
export function installFakeNet(net: FakeNet, options: { streams?: boolean; abortAny?: boolean; bitmaps?: boolean } = {}): void {
  vi.stubGlobal('fetch', net.fetch);
  vi.stubGlobal('Request', FakeRequest);
  vi.stubGlobal('Headers', FakeHeaders);
  vi.stubGlobal('Response', FakeResponse);
  vi.stubGlobal('ProgressEvent', FakeProgressEvent);
  vi.stubGlobal('DOMParser', FakeDOMParser);
  vi.stubGlobal('createImageBitmap', options.bitmaps === false ? undefined : net.createImageBitmap);
  if (options.streams === false) vi.stubGlobal('ReadableStream', undefined);
  if (options.abortAny === false) vi.stubGlobal('AbortSignal', Object.assign(function AbortSignalWithoutAny() {}, { abort: AbortSignal.abort }));
}
