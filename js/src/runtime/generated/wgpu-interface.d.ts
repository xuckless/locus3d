// Types for wgpu-interface.js, Odin's vendor/wgpu/wgpu.js wrapped by tools/build.sh as a factory over its free globals.
import type { WgpuMemory } from '../wgpu.ts';

export interface WebGPUInterface {
  getInterface(): Record<string, (...args: never[]) => unknown>;
}

/** Evaluates wgpu.js with the given stand-ins for `window`, `document` and `HTMLCanvasElement`; returns its class. */
export const loadWebGPUInterface: (
  window: { odin?: unknown },
  document: { querySelector(selector: string): unknown },
  HTMLCanvasElement: abstract new (...args: never[]) => unknown,
) => new (mem: WgpuMemory) => WebGPUInterface;
