// Declarative configuration of the visual harness: Chromium launch profiles, output paths, defaults.
import { resolve } from 'node:path';

const here = import.meta.dirname;

/**
 * Chromium launch profiles, verified on Fedora x86_64 with Playwright's chromium-headless-shell 159
 * (see probe-gpu.ts). `swiftshader` is the CI profile: software Vulkan gives both a WebGPU adapter
 * (isFallbackAdapter=false, architecture "swiftshader") and WebGL2, deterministically, with no GPU.
 * It must run ANGLE on Vulkan-over-SwiftShader (`--use-angle=vulkan --use-vulkan=swiftshader`), not
 * `--use-angle=swiftshader`: with GL-on-SwiftShader the compositor cannot import Dawn's Vulkan WebGPU
 * surface, so screenshots and canvas readbacks of WebGPU canvases (main thread or OffscreenCanvas) are blank.
 * `gpu` uses the real Vulkan GPU and is for local runs only (pixels differ from CI).
 */
export const CHROMIUM_PROFILES = {
  swiftshader: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan', '--use-vulkan=swiftshader', '--enable-unsafe-swiftshader'],
  gpu: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan'],
} as const;

export type ChromiumProfile = keyof typeof CHROMIUM_PROFILES;

/** Profile used unless LOCUS_CHROMIUM_PROFILE overrides it. */
export const DEFAULT_PROFILE: ChromiumProfile = 'swiftshader';

export const PATHS = {
  pageRoot: resolve(here, 'page'),
  out: resolve(here, 'out'),
  locusEntry: resolve(here, '../../js/src/index.ts'),
  locusWebgpuEntry: resolve(here, '../../js/src/webgpu.ts'),
};
