// Loader and typed wrapper for naga_glue.wasm (preprocess + translate); same code runs in node and the browser.
export type PpResult = { ok: true; tokens: [string, number][] } | { ok: false; error: string; line: number };
export type NagaError = { msg: string; line: number; col: number };
export type NagaResult =
  | { ok: true; wgsl: string; globals: any[]; io: any }
  | { ok: false; stage: string; errors: NagaError[] };

export interface NagaWasm {
  preprocess(src: string): PpResult;
  translate(src: string, stage: 'vertex' | 'fragment'): NagaResult;
}

export async function loadNaga(bytes: BufferSource): Promise<NagaWasm> {
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const x = instance.exports as any;
  const enc = new TextEncoder();
  const dec = new TextDecoder();
  const call = (src: string, fn: (p: number, n: number) => number): any => {
    const b = enc.encode(src);
    const p = x.alloc(b.length);
    new Uint8Array(x.memory.buffer, p, b.length).set(b);
    const n = fn(p, b.length);
    x.dealloc(p, b.length);
    return JSON.parse(dec.decode(new Uint8Array(x.memory.buffer, x.result_ptr(), n)));
  };
  return {
    preprocess: (src) => call(src, (p, n) => x.preprocess(p, n)),
    translate: (src, stage) => call(src, (p, n) => x.translate(p, n, stage === 'vertex' ? 0 : 1)),
  };
}
