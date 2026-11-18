// Console logging helpers shared by the math classes (warn, warnOnce, error, log) and the hook to redirect them.
// Translated from three.js r187 src/utils.js (console section only).

type ConsoleFunction = (type: string, message: string, ...params: unknown[]) => void;
interface StackTraceLike {
  isStackTrace?: boolean;
  getLocation(): string;
  getError(message: string): unknown;
}

const _cache: Record<string, boolean> = {};

let _setConsoleFunction: ConsoleFunction | null = null;

export function setConsoleFunction(fn: ConsoleFunction | null): void {
  _setConsoleFunction = fn;
}

export function getConsoleFunction(): ConsoleFunction | null {
  return _setConsoleFunction;
}

export function log(...params: unknown[]): void {
  const message = 'THREE.' + params.shift();

  if (_setConsoleFunction) {
    _setConsoleFunction('log', message, ...params);
  } else {
    console.log(message, ...params);
  }
}

function enhanceLogMessage(params: unknown[]): unknown[] {
  const message = params[0];

  if (typeof message === 'string' && message.startsWith('TSL:')) {
    const stackTrace = params[1] as StackTraceLike | undefined;

    if (stackTrace && stackTrace.isStackTrace) {
      params[0] += ' ' + stackTrace.getLocation();
    } else {
      params[1] = 'Stack trace not available. Enable "THREE.Node.captureStackTrace" to capture stack traces.';
    }
  }

  return params;
}

export function warn(...params: unknown[]): void {
  params = enhanceLogMessage(params);

  const message = 'THREE.' + params.shift();

  if (_setConsoleFunction) {
    _setConsoleFunction('warn', message, ...params);
  } else {
    const stackTrace = params[0] as StackTraceLike | undefined;

    if (stackTrace && stackTrace.isStackTrace) {
      console.warn(stackTrace.getError(message));
    } else {
      console.warn(message, ...params);
    }
  }
}

export function error(...params: unknown[]): void {
  params = enhanceLogMessage(params);

  const message = 'THREE.' + params.shift();

  if (_setConsoleFunction) {
    _setConsoleFunction('error', message, ...params);
  } else {
    const stackTrace = params[0] as StackTraceLike | undefined;

    if (stackTrace && stackTrace.isStackTrace) {
      console.error(stackTrace.getError(message));
    } else {
      console.error(message, ...params);
    }
  }
}

export function warnOnce(...params: unknown[]): void {
  const message = params.join(' ');

  if (message in _cache) return;

  _cache[message] = true;

  warn(...params);
}

const TYPED_ARRAYS = {
  Int8Array: Int8Array,
  Uint8Array: Uint8Array,
  Uint8ClampedArray: Uint8ClampedArray,
  Int16Array: Int16Array,
  Uint16Array: Uint16Array,
  Int32Array: Int32Array,
  Uint32Array: Uint32Array,
  Float32Array: Float32Array,
  Float64Array: Float64Array,
};

/** Creates a typed array of the named type from `buffer` (an ArrayBuffer or a plain array of numbers; three's getTypedArray). */
export function getTypedArray( type: string, buffer: ArrayBuffer | ArrayLike<number> ): Int8Array | Uint8Array | Uint8ClampedArray | Int16Array | Uint16Array | Int32Array | Uint32Array | Float32Array | Float64Array {

  return new ( TYPED_ARRAYS as unknown as Record<string, new ( buffer: ArrayBuffer | ArrayLike<number> ) => Float32Array> )[ type ]!( buffer );

}

/** True for typed arrays and false for DataView and plain objects (three's isTypedArray). */
export function isTypedArray( array: unknown ): boolean {

  return ArrayBuffer.isView( array ) && ! ( array instanceof DataView );

}

/** Whether an index array needs 32-bit storage (three's arrayNeedsUint32; 65535 is reserved for primitive restart). */
export function arrayNeedsUint32( array: ArrayLike<number> ): boolean {

  // assumes larger values usually on last

  for ( let i = array.length - 1; i >= 0; -- i ) {

    if ( array[ i ]! >= 65535 ) return true; // account for PRIMITIVE_RESTART_FIXED_INDEX, #24565

  }

  return false;

}

/** Creates an XHTML element with the given tag name (three's createElementNS; needs a DOM `document`). */
export function createElementNS<K extends keyof HTMLElementTagNameMap>( name: K ): HTMLElementTagNameMap[ K ];
export function createElementNS( name: string ): HTMLElement;
export function createElementNS( name: string ): HTMLElement {

  return document.createElementNS( 'http://www.w3.org/1999/xhtml', name ) as HTMLElement;

}
