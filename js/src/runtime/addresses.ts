// Link-time addresses of the engine's static regions: every abi_* export of platform/web/abi.odin, read once.
// What lies at these addresses (offsets, sizes, strides, enum values) comes from the generated js/src/abi/abi.ts.

/** Every address JS reads from the engine, by abi_* export suffix. Missing or extra exports fail readAddresses. */
export const ADDRESS_KEYS = [
  'query_stack_top', 'query_tls_base', 'query_out',
  'engine_init_count', 'pools', 'channel', 'requests',
] as const;

export type AddressKey = (typeof ADDRESS_KEYS)[number];
export type Addresses = Readonly<Record<AddressKey, number>>;

/** Evaluates every abi_* export of `exports` once. Throws if the engine and this table disagree. */
export const readAddresses = (exports: WebAssembly.Exports): Addresses => {
  const found = new Map<string, number>();
  for (const [name, value] of Object.entries(exports)) {
    if (name.startsWith('abi_') && typeof value === 'function') found.set(name.slice(4), Number((value as () => number | bigint)()));
  }
  const missing = ADDRESS_KEYS.filter((k) => !found.has(k));
  const extra = [...found.keys()].filter((k) => !(ADDRESS_KEYS as readonly string[]).includes(k));
  if (missing.length > 0 || extra.length > 0) {
    throw new Error(`engine ABI mismatch: missing [${missing.join(', ')}], unexpected [${extra.join(', ')}]`);
  }
  return Object.fromEntries(found) as Addresses;
};
