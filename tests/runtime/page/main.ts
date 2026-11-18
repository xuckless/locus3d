// Runtime test page: runs the test named by ?test= (table below) and publishes one result on window.__result.

/** test name -> module whose `run(params)` resolves with that test's result. */
const TESTS = {
  'frame-commit': () => import('./frame-commit.ts'),
  boot: () => import('./boot.ts'),
  'scene-graph': () => import('./scene-graph.ts'),
  memory: () => import('./memory.ts'),
  geometry: () => import('./geometry.ts'),
  renderer: () => import('./renderer.ts'),
} as const;

export type TestName = keyof typeof TESTS;

export type PageResult = { state: 'running' } | { state: 'done'; value: unknown } | { state: 'failed'; message: string };

declare global {
  interface Window { __result: PageResult }
}

const params = new URLSearchParams(location.search);
const name = params.get('test') as TestName;
window.__result = { state: 'running' };
try {
  if (!(name in TESTS)) throw new Error(`unknown test "${name}"`);
  window.__result = { state: 'done', value: await (await TESTS[name]()).run(params) };
} catch (e) {
  window.__result = { state: 'failed', message: e instanceof Error ? `${e.name}: ${e.message}\n${e.stack}` : String(e) };
}
