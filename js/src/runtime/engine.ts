// Instantiating the engine module: the engine instance (owns init and the GPU) and the read-only query instance on main.
import { Gpu_Phase, QUERY_TLS_CAPACITY } from '../abi/abi.ts';
import { readAddresses, type Addresses } from './addresses.ts';
import { consumeCommits, markPresented, type ChannelWords } from './frame-protocol.ts';
import { buildImports, type HostHandlers } from './imports.ts';
import type { EngineMemory } from './memory.ts';
import { createWgpuImports, forbiddenWgpuImports } from './wgpu.ts';

/** Exports of platform/web, typed. abi_* exports are read separately by readAddresses. */
export interface EngineExports {
  locus_version(): number;
  engine_init(): void;
  gpu_start(): void;
  pools_grow(): number;
  frame_apply(bufferIndex: number): number;
  frame_render(): number;
  query_world_position(handle: number): number;
  probe_engine_world(handle: number): number;
  probe_positions_uniform(source: number, first: number, count: number): number;
  probe_gpu_buffers(): number;
  __stack_pointer: WebAssembly.Global;
  __tls_size: WebAssembly.Global;
  __wasm_init_tls(base: number): void;
}

export interface EngineInstance {
  exports: EngineExports;
  addresses: Addresses;
}

/**
 * The engine instance: runs the once-only engine_init. Must be the first instance over `mem` (AGENTS.md
 * "Multi-instance rules"). The GPU is not started here; call exports.gpu_start() when the host is listening.
 */
export const instantiateEngine = async (
  module: WebAssembly.Module,
  mem: EngineMemory,
  canvas: HTMLCanvasElement | OffscreenCanvas,
  host: HostHandlers,
  label: string,
): Promise<EngineInstance> => {
  const wgpu = createWgpuImports(mem.memory, canvas);
  const instance = await WebAssembly.instantiate(module, buildImports(module, mem.memory, label, host, wgpu.imports));
  wgpu.bind(instance.exports);
  const exports = instance.exports as unknown as EngineExports;
  exports.engine_init();
  return { exports, addresses: readAddresses(instance.exports) };
};

/**
 * The main-thread query instance over the engine's shared memory. Before any other call it gets its own stack and
 * TLS block (regions the engine reports in `addresses`); afterwards only read-only query_* entry points may be called.
 */
export const instantiateQuery = async (module: WebAssembly.Module, mem: EngineMemory, addresses: Addresses, host: HostHandlers): Promise<EngineExports> => {
  const instance = await WebAssembly.instantiate(module, buildImports(module, mem.memory, 'query', host, forbiddenWgpuImports(module, 'query instance')));
  const exports = instance.exports as unknown as EngineExports;
  const tlsSize = Number(exports.__tls_size.value);
  if (tlsSize > QUERY_TLS_CAPACITY) throw new Error(`engine TLS block (${tlsSize} B) exceeds the query TLS region (${QUERY_TLS_CAPACITY} B)`);
  exports.__stack_pointer.value = addresses.query_stack_top;
  exports.__wasm_init_tls(addresses.query_tls_base);
  return exports;
};

/** Where GPU reports go once the device is ready (before that they settle `ready`). */
export interface LateReports {
  error(message: string): void;
  failure(message: string): void;
}

/**
 * Host handlers for the engine instance. `ready` resolves when the RHI reaches Ready and rejects with the last
 * reported error if it fails first; reports after Ready go to `late`.
 */
export const createGpuHost = (late: LateReports) => {
  let settled = false;
  let lastError = 'WebGPU device acquisition failed';
  let settle!: { resolve: () => void; reject: (e: Error) => void };
  const ready = new Promise<void>((resolve, reject) => { settle = { resolve, reject }; });
  const host: HostHandlers = {
    gpuPhase: (phase) => {
      if (phase === Gpu_Phase.Ready && !settled) { settled = true; settle.resolve(); }
      if (phase !== Gpu_Phase.Failed) return;
      if (settled) late.failure(lastError);
      else { settled = true; settle.reject(new Error(lastError)); }
    },
    error: (message) => {
      lastError = message;
      if (settled) late.error(message);
    },
  };
  return { host, ready };
};

/**
 * One engine frame on the engine thread: apply every Ready commit, render the render state, mark it presented.
 * Records the frame's CPU times in the channel's diagnostics words. Returns the commit id rendered, or 0 when there
 * was nothing new.
 */
export const stepEngine = (ch: ChannelWords, exports: EngineExports): number => {
  const t0 = performance.now();
  const newest = consumeCommits(ch, (i) => exports.frame_apply(i));
  if (newest === 0) return 0;
  const t1 = performance.now();
  exports.frame_render();
  ch.f64[ch.applyMs] = t1 - t0;
  ch.f64[ch.renderMs] = performance.now() - t1;
  ch.i32[ch.frames]! += 1;
  markPresented(ch, newest);
  return newest;
};
