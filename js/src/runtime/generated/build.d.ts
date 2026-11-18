// Types for build.js, which tools/build.sh generates: engine binaries and memory limits per build variant.

export interface BuildVariant {
  url: URL;
  initialPages: number;
  maximumPages: number;
}

export const BUILD_MODE: 'debug' | 'release';
/** `shared`: imports a shared memory (worker-shared mode). `single`: imports a non-shared memory (main-single mode). */
export const VARIANTS: { shared: BuildVariant; single: BuildVariant };
