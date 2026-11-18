// Pass/fail conditions of the browser runtime tests, shared by tests/runtime/run.ts (Chromium) and tests/crossbrowser/evaluate.ts (other browsers).
import type { BootFailure, BootResult } from './page/boot.ts';
import type { FrameCommitResult } from './page/frame-commit.ts';

/** A protocol run must see many thousands of commits for "never tears" to mean something. */
export const MIN_PROTOCOL_OBSERVATIONS = 5000;

/** The messages of the conditions that hold (an empty list is a pass). */
export const problems = (conditions: [boolean, string][]): string[] => conditions.filter(([bad]) => bad).map(([, m]) => m);

/** The commit protocol run: no torn or reordered frames, enough commits seen, the engine ended on main's last value. */
export const protocolProblems = (r: Pick<FrameCommitResult, 'stats' | 'mainLastValue'>): string[] => problems([
  [r.stats.mixed !== 0, `engine observed ${r.stats.mixed} mixed frames`],
  [r.stats.backwards !== 0, `commits applied out of order ${r.stats.backwards} times`],
  [r.stats.observed < MIN_PROTOCOL_OBSERVATIONS, `only ${r.stats.observed} commits observed (< ${MIN_PROTOCOL_OBSERVATIONS})`],
  [r.stats.finalValue !== r.mainLastValue, `engine ended at ${r.stats.finalValue}, main's last value was ${r.mainLastValue}`],
]);

/** A negative control (live or bypass commits) must observe tearing, otherwise the test could not fail. */
export const tearingControlProblems = (r: Pick<FrameCommitResult, 'stats'>): string[] =>
  problems([[r.stats.mixed === 0, 'negative control did not observe tearing (the test could not fail)']]);

/** Engine boot in `mode`: one `engine_init`, the query instance's stack as the mode requires, a correct query answer. */
export const bootProblems = (mode: string, r: BootResult): string[] => problems([
  [r.mode !== mode, `ran in mode ${r.mode}`],
  [r.initCount !== 1, `engine_init ran ${r.initCount} times`],
  // worker-shared: a separate query instance on its own stack, balanced after calls. main-single: queries run on the
  // one engine instance, which must not be using the (unused) query stack.
  [mode === 'worker-shared' && r.querySp !== r.queryStackTop, `query instance sp ${r.querySp} is not its own stack top ${r.queryStackTop}`],
  [mode === 'main-single' && r.querySp === r.queryStackTop, 'main-single engine instance runs on the query stack'],
  [r.worldPosition.join() !== '111,22,33', `query_world_position returned [${r.worldPosition}] instead of [111,22,33]`],
]);

/** Boot without WebGPU: `init()` must reject, with a message, instead of hanging or resolving. */
export const bootFailureProblems = (r: BootFailure): string[] =>
  problems([[!r.rejected, 'init() resolved although the engine cannot start'], [r.message.length === 0, 'rejection carries no message']]);
