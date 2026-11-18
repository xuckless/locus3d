// The engine's explicit import table (replaces Odin's odin.js, which assumes `window`): odin_env, locus_host, wgpu.
import { readUtf8 } from './memory.ts';

/** Callbacks the engine invokes through `locus_host` (see platform/web/host.odin). */
export interface HostHandlers {
  /** A Gpu_Phase value (js/src/abi/abi.ts). */
  gpuPhase(phase: number): void;
  error(message: string): void;
}

/** odin_env: the Odin js_wasm32 runtime's imports. `label` tags console output with the instance it came from. */
const odinEnv = (memory: WebAssembly.Memory, label: string): WebAssembly.ModuleImports => ({
  write: (_fd: number, ptr: number, len: number) => console.log(`[locus3d ${label}] ${readUtf8(memory.buffer, ptr, len)}`),
  trap: () => { throw new Error(`[locus3d ${label}] engine trap`); },
  abort: () => { throw new Error(`[locus3d ${label}] engine abort`); },
  // getRandomValues rejects shared views, so fill a private array and copy.
  rand_bytes: (ptr: number, len: number) => new Uint8Array(memory.buffer, ptr, len).set(crypto.getRandomValues(new Uint8Array(len))),
  sin: Math.sin,
  cos: Math.cos,
  sqrt: Math.sqrt,
  pow: Math.pow,
  ln: Math.log,
  exp: Math.exp,
  fmuladd: (a: number, b: number, c: number) => a * b + c,
  ldexp: (x: number, e: number) => x * Math.pow(2, e),
  time_now: () => BigInt(Date.now()) * 1_000_000n,
  tick_now: () => performance.now(),
});

const locusHost = (memory: WebAssembly.Memory, host: HostHandlers): WebAssembly.ModuleImports => ({
  gpu_phase_changed: (phase: number) => host.gpuPhase(phase),
  report_error: (ptr: number, len: number) => host.error(readUtf8(memory.buffer, ptr, len)),
});

/** Full import object for `module`. Throws naming every import the module needs that this table does not provide. */
export const buildImports = (
  module: WebAssembly.Module,
  memory: WebAssembly.Memory,
  label: string,
  host: HostHandlers,
  wgpu: WebAssembly.ModuleImports,
): WebAssembly.Imports => {
  const imports: WebAssembly.Imports = { env: { memory }, odin_env: odinEnv(memory, label), locus_host: locusHost(memory, host), wgpu };
  const missing = WebAssembly.Module.imports(module)
    .filter((imp) => !(imp.module in imports && imp.name in imports[imp.module]!))
    .map((imp) => `${imp.module}.${imp.name}`);
  if (missing.length > 0) throw new Error(`engine imports not provided: ${missing.join(', ')}`);
  return imports;
};
