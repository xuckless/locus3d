// Run-mode selection (js/src/runtime/modes.ts): the capability table picks exactly one mode.
import { describe, expect, it } from 'vitest';
import { selectMode, type Capabilities } from '../../../js/src/runtime/modes.ts';

const ALL: Capabilities = { crossOriginIsolated: true, sharedArrayBuffer: true, offscreenCanvas: true, webgpu: true };

describe('selectMode', () => {
  it('chooses worker-shared only when every capability is present', () => {
    expect(selectMode(ALL)).toBe('worker-shared');
  });

  it.each(Object.keys(ALL) as (keyof Capabilities)[])('falls back to main-single without %s', (missing) => {
    expect(selectMode({ ...ALL, [missing]: false })).toBe('main-single');
  });
});
