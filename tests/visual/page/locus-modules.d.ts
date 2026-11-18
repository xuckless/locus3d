// Types the `locus3d/webgpu` alias (see vite.config.ts) for the harness page; the root tsconfig only maps `locus3d`.
declare module 'locus3d/webgpu' {
  export * from '../../../js/src/webgpu.ts';
}
