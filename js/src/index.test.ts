// Smoke test: the package entry exposes the targeted Three.js revision.
import { describe, expect, it } from 'vitest';
import { REVISION } from './index.ts';

describe('locus3d entry', () => {
  it('exports REVISION', () => {
    expect(REVISION).toBe('187');
  });
});
