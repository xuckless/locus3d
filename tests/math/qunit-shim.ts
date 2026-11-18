// Minimal QUnit-on-Vitest adapter (module/test/assert) so three.js's own math unit tests run unchanged against locus3d.
// Also carries three's test constants (math-constants.js) and console level wrapper (console-wrapper.js).
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { Vector2 } from '../../js/src/math/Vector2.ts';
import { Vector3 } from '../../js/src/math/Vector3.ts';

function deepEq(a: unknown, b: unknown, ignorePrototype = false): boolean {
  if (a === b) return true;
  if (typeof a === 'number' && typeof b === 'number') return Number.isNaN(a) && Number.isNaN(b);
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (!ignorePrototype && Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
  if (Array.isArray(a)) {
    const bb = b as unknown[];
    return a.length === bb.length && a.every((_, i) => deepEq(a[i], bb[i], ignorePrototype));
  }
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.length !== kb.length) return false;
  return ka.every((k) => k in b && deepEq((a as Record<string, unknown>)[k], (b as Record<string, unknown>)[k], ignorePrototype));
}

// three's utils/SmartComparer.js (used by QUnit.assert.smartEqual): deep compare that ignores functions, `uuid` and `id`, and defers to `.equals`.
function smartEq(a: any, b: any): boolean {
  if (a === b) return true;
  if (a == null || b == null) return a == b;
  if (typeof a === 'function' && typeof b === 'function') return true;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a)) return a.length === b.length && a.every((_: unknown, i: number) => smartEq(a[i], b[i]));
  if (a.equals) return !!a.equals(b);
  if (typeof a !== 'object' || typeof b !== 'object') return false;
  const ka = Object.keys(a);
  const kb = Object.keys(b);
  if (ka.some((k) => !kb.includes(k)) || kb.some((k) => !ka.includes(k))) return false;
  return ka.every((k) => k === 'uuid' || k === 'id' || smartEq(a[k], b[k]));
}

export class Assert {
  #steps: unknown[] = [];
  ok(value: unknown, message?: string) { expect(Boolean(value), message).toBe(true); }
  notOk(value: unknown, message?: string) { expect(Boolean(value), message).toBe(false); }
  equal(a: unknown, b: unknown, message?: string) { expect(a == b, message ?? `${String(a)} == ${String(b)}`).toBe(true); }
  notEqual(a: unknown, b: unknown, message?: string) { expect(a != b, message).toBe(true); }
  strictEqual(a: unknown, b: unknown, message?: string) { expect(a === b || (Number.isNaN(a) && Number.isNaN(b)), message ?? `${String(a)} === ${String(b)}`).toBe(true); }
  notStrictEqual(a: unknown, b: unknown, message?: string) { expect(a !== b, message).toBe(true); }
  smartEqual(a: unknown, b: unknown, message?: string) { expect(smartEq(a, b), message ?? `${JSON.stringify(a)} smartEqual ${JSON.stringify(b)}`).toBe(true); }
  deepEqual(a: unknown, b: unknown, message?: string) { expect(deepEq(a, b), message ?? `${JSON.stringify(a)} deepEqual ${JSON.stringify(b)}`).toBe(true); }
  notDeepEqual(a: unknown, b: unknown, message?: string) { expect(deepEq(a, b), message).toBe(false); }
  // QUnit propEqual: own enumerable properties only, prototypes ignored.
  propEqual(a: unknown, b: unknown, message?: string) { expect(deepEq(a, b, true), message ?? `${JSON.stringify(a)} propEqual ${JSON.stringify(b)}`).toBe(true); }
  notPropEqual(a: unknown, b: unknown, message?: string) { expect(deepEq(a, b, true), message).toBe(false); }
  numEqual(a: number, b: number, message?: string) { expect(Math.abs(a - b) < 0.1, message ?? `${a} should be equal to ${b}`).toBe(true); }
  expect(_count: number) { /* QUnit assertion counting is not used by Vitest */ }
  step(name: unknown) { this.#steps.push(name); }
  verifySteps(expected: unknown[], message?: string) { expect(this.#steps, message).toEqual(expected); this.#steps = []; }
  throws(fn: () => void, expected?: RegExp | (new (...a: never[]) => Error) | string, message?: string) {
    let error: unknown;
    try { fn(); } catch (e) { error = e; }
    expect(error !== undefined, message).toBe(true);
    if (expected instanceof RegExp) expect(String((error as Error)?.message ?? error), message).toMatch(expected);
  }
}

/** three's qunit-utils `equalKey`: loose-equality check of one key of an object against its reference. */
// eslint-disable-next-line @typescript-eslint/no-explicit-any -- compares keys of any objects
export const equalKey = ( assert: Assert, obj: any, ref: any, key: string ): void => {

  assert.ok( obj[ key ] == ref[ key ], obj[ key ] + ' should be equal to ' + ref[ key ] + ' for key "' + key + '"' );

};

export const QUnit = {
  module(name: string, fn?: (hooks: { before: typeof beforeAll; beforeEach: typeof beforeEach; after: typeof afterAll; afterEach: typeof afterEach }) => void) {
    describe(name, fn && (() => fn({ before: beforeAll, beforeEach, after: afterAll, afterEach })));
  },
  test(name: string, fn: (assert: Assert) => void) { it(name, () => fn(new Assert())); },
  testDone(fn: () => void) { afterEach(fn); },
};

// three's utils/math-constants.js
export const x = 2;
export const y = 3;
export const z = 4;
export const w = 5;
export const negInf2 = new Vector2(-Infinity, -Infinity);
export const posInf2 = new Vector2(Infinity, Infinity);
export const negOne2 = new Vector2(-1, -1);
export const zero2 = new Vector2();
export const one2 = new Vector2(1, 1);
export const two2 = new Vector2(2, 2);
export const negInf3 = new Vector3(-Infinity, -Infinity, -Infinity);
export const posInf3 = new Vector3(Infinity, Infinity, Infinity);
export const zero3 = new Vector3();
export const one3 = new Vector3(1, 1, 1);
export const two3 = new Vector3(2, 2, 2);
export const eps = 0.0001;

// three's utils/console-wrapper.js: lets a test silence the console output it provokes on purpose.
export const CONSOLE_LEVEL = { OFF: 0, ERROR: 1, WARN: 2, LOG: 3, INFO: 4, DEBUG: 5, ALL: 6, DEFAULT: 6 };

type LeveledConsole = Console & { level: number };
const leveled = console as LeveledConsole;
leveled.level = CONSOLE_LEVEL.DEFAULT;
const wrap = (method: 'error' | 'warn', level: number) => {
  const original = console[method].bind(console);
  console[method] = (...args: unknown[]) => { if (leveled.level >= level) original(...args); };
};
wrap('error', CONSOLE_LEVEL.ERROR);
wrap('warn', CONSOLE_LEVEL.WARN);
