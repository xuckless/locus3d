// Typed-array storage for Real (facade-visible transform) fields; follows the schema's one-line f32/f64 switch (S9).
import { Real } from '../abi/abi.ts';

const REAL_ARRAYS = { Float32Array, Float64Array } as const;

/** Constructor of the typed array that stores Real fields, in engine memory and in detached facades alike. */
export const RealArray = REAL_ARRAYS[Real.array];
export type RealArray = typeof RealArray extends Float64ArrayConstructor ? Float64Array<ArrayBufferLike> : Float32Array<ArrayBufferLike>;
