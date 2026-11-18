// Instantiates the spike module over a given shared memory and configures an instance's stack and TLS.

/** Minimal odin_env imports (Odin's odin.js needs `window`, so it cannot run in a Worker). */
const odinEnv = (memory, label) => {
  const bytes = (ptr, len) => new Uint8Array(memory.buffer, ptr, len);
  // TextDecoder and getRandomValues reject SharedArrayBuffer-backed views, so copy first.
  const text = (ptr, len) => new TextDecoder().decode(bytes(ptr, len).slice());
  return {
    write: (fd, ptr, len) => console.log(`[${label}] ${text(ptr, len)}`),
    trap: () => { throw new Error(`[${label}] odin trap`); },
    abort: () => { throw new Error(`[${label}] odin abort`); },
    rand_bytes: (ptr, len) => bytes(ptr, len).set(crypto.getRandomValues(new Uint8Array(len))),
    sin: Math.sin,
    cos: Math.cos,
    sqrt: Math.sqrt,
    pow: Math.pow,
    ln: Math.log,
    exp: Math.exp,
    fmuladd: (a, b, c) => a * b + c,
    ldexp: (x, e) => x * Math.pow(2, e),
    time_now: () => BigInt(Date.now()) * 1_000_000n,
    tick_now: () => performance.now(),
  };
};

/** Instantiates `module` over `memory`; fails loudly on any import this table does not provide. */
export const instantiate = async (module, memory, label) => {
  const env = odinEnv(memory, label);
  const missing = WebAssembly.Module.imports(module)
    .filter((imp) => !(imp.module === 'env' && imp.name === 'memory') && !(imp.module === 'odin_env' && imp.name in env))
    .map((imp) => `${imp.module}.${imp.name}`);
  if (missing.length > 0) throw new Error(`unprovided imports: ${missing.join(', ')}`);
  const instance = await WebAssembly.instantiate(module, { env: { memory }, odin_env: env });
  return instance.exports;
};

/** Every abi_* export, evaluated once, keyed by its suffix. Odin is the single source of these values. */
export const readAbi = (exports) =>
  Object.fromEntries(Object.entries(exports).filter(([k]) => k.startsWith('abi_')).map(([k, f]) => [k.slice(4), Number(f())]));

/**
 * How a main-thread instance gets its runtime regions. Must run before any other call into it.
 * `own`: private stack + TLS block (the rule). `shared`: linker defaults, i.e. the worker's stack (negative control).
 */
export const STACK_MODES = {
  own: (exports, abi) => {
    if (exports.__tls_size.value > abi.query_tls_capacity) throw new Error(`TLS ${exports.__tls_size.value} > capacity ${abi.query_tls_capacity}`);
    exports.__stack_pointer.value = abi.query_stack_top;
    exports.__wasm_init_tls(abi.query_tls_base);
  },
  shared: () => {},
};

/** Snapshot of an instance's runtime globals, for the report. */
export const runtimeGlobals = (exports) => ({
  stackPointer: exports.__stack_pointer.value,
  tlsBase: exports.__tls_base.value,
  tlsSize: exports.__tls_size.value,
});
