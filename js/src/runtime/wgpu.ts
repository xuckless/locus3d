// Adapter that runs Odin's unmodified wgpu.js against engine memory (shared or not) and one canvas, in a Worker or on main.
//
// wgpu.js expects an odin.js WasmMemoryInterface (which assumes `window`) and resolves surfaces with
// `document.querySelector` + `instanceof HTMLCanvasElement`. Instead of shimming globals or patching it:
//   - WgpuMemory below implements exactly the members wgpu.js uses, safely on a SharedArrayBuffer and on a
//     resizable ArrayBuffer (strings are copied before decoding, since TextDecoder rejects shared views;
//     writeBuffer/writeTexture accept shared views per the WebGPU IDL but not resizable ones, which are copied);
//   - tools/build.sh wraps the file as a factory whose `window`, `document` and `HTMLCanvasElement` are
//     parameters, so the surface lookup returns this engine's canvas (HTMLCanvasElement or OffscreenCanvas).
import { loadWebGPUInterface } from './generated/wgpu-interface.js';
import { readUtf8 } from './memory.ts';

/** The subset of odin.js's WasmMemoryInterface that wgpu.js calls (inventory of `this.mem.*` in wgpu.js). */
export class WgpuMemory {
  /** js_wasm32: `int`/`uint`/pointers are 4 bytes. */
  readonly intSize = 4;
  exports: WebAssembly.Exports | null = null;
  #view: DataView;

  constructor(readonly memory: WebAssembly.Memory) {
    this.#view = new DataView(memory.buffer);
  }

  /** Re-binds after growth: a grown shared memory hands out a new, longer buffer; a grown plain one detaches. */
  get #dv(): DataView {
    const buffer = this.memory.buffer;
    if (this.#view.buffer !== buffer) this.#view = new DataView(buffer);
    return this.#view;
  }

  loadU16(addr: number): number { return this.#dv.getUint16(addr, true); }
  loadU32(addr: number): number { return this.#dv.getUint32(addr, true); }
  loadI32(addr: number): number { return this.#dv.getInt32(addr, true); }
  loadU64(addr: number): number { return this.#dv.getUint32(addr, true) + this.#dv.getUint32(addr + 4, true) * 4294967296; }
  loadF32(addr: number): number { return this.#dv.getFloat32(addr, true); }
  loadF64(addr: number): number { return this.#dv.getFloat64(addr, true); }
  loadUint(addr: number): number { return this.loadU32(addr); }
  loadPtr(addr: number): number { return this.loadU32(addr); }
  loadB32(addr: number): boolean { return this.loadU32(addr) !== 0; }
  /**
   * Data for writeBuffer/writeTexture. WebGPU accepts shared views but rejects views on a resizable buffer
   * (main-single memory after toResizableBuffer()), so those are copied.
   */
  loadBytes(ptr: number, len: number | bigint): Uint8Array {
    const view = new Uint8Array(this.memory.buffer, ptr, Number(len));
    return (this.memory.buffer as { resizable?: boolean }).resizable === true ? view.slice() : view; // ES2024 field
  }
  loadString(ptr: number, len: number | bigint): string { return readUtf8(this.memory.buffer, ptr, Number(len)); }

  storeI32(addr: number, value: number): void { this.#dv.setInt32(addr, value, true); }
  storeU32(addr: number, value: number): void { this.#dv.setUint32(addr, value, true); }
  storeUint(addr: number, value: number): void { this.storeU32(addr, value); }
  /** Same arithmetic as odin.js (tolerates undefined limits, which become 0). */
  storeU64(addr: number, value: number | bigint): void {
    this.#dv.setUint32(addr, Number(value), true);
    const hi = typeof value === 'bigint' ? value / 4294967296n : Number(value) / 4294967296;
    this.#dv.setUint32(addr + 4, Math.floor(Number(hi)), true);
  }
  /** Returns the UTF-8 byte length written (may differ from `value.length`). */
  storeString(addr: number, value: string): number {
    const src = new TextEncoder().encode(value);
    new Uint8Array(this.memory.buffer, addr, src.length).set(src);
    return src.length;
  }
}

type Canvas = HTMLCanvasElement | OffscreenCanvas;

/** wgpu import table bound to `canvas`. Call `bind(exports)` right after instantiation, before any GPU call. */
export const createWgpuImports = (memory: WebAssembly.Memory, canvas: Canvas) => {
  const WebGPUInterface = loadWebGPUInterface(
    {}, // receives `odin.WebGPUInterface`; never the real window
    { querySelector: () => canvas }, // the engine has one canvas; any selector resolves to it
    canvas.constructor as abstract new () => Canvas,
  );
  const mem = new WgpuMemory(memory);
  const gpu = new WebGPUInterface(mem);
  return {
    imports: gpu.getInterface() as WebAssembly.ModuleImports,
    bind: (exports: WebAssembly.Exports) => { mem.exports = exports; },
  };
};

/** wgpu imports for an instance that must never touch the GPU (the query instance): every call throws. */
export const forbiddenWgpuImports = (module: WebAssembly.Module, label: string): WebAssembly.ModuleImports =>
  Object.fromEntries(
    WebAssembly.Module.imports(module)
      .filter((imp) => imp.module === 'wgpu')
      .map((imp) => [imp.name, () => { throw new Error(`${label}: GPU call ${imp.name} is not allowed in this instance`); }]),
  );
