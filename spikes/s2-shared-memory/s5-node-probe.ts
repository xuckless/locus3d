// S5 address-space probe (Linux, Node/V8): virtual size and RSS of wasm memories by `maximum`, shared vs not. Usage: pnpm exec tsx spikes/s2-shared-memory/s5-node-probe.ts
import { readFileSync } from 'node:fs';

const PAGE = 65536;
const MiB = 1024 * 1024;

const status = () => {
  const text = readFileSync('/proc/self/status', 'utf8');
  const kib = (key: string) => Number(new RegExp(`${key}:\\s+(\\d+)`).exec(text)?.[1] ?? NaN);
  return { vmMiB: kib('VmSize') / 1024, rssMiB: kib('VmRSS') / 1024 };
};

/** Each config is created 4 times and kept alive, so the deltas are per-memory averages. */
const CONFIGS = [
  { shared: true, maximumPages: 4096 },
  { shared: true, maximumPages: 16384 },
  { shared: true, maximumPages: 65536 },
  { shared: false, maximumPages: 4096 },
  { shared: false, maximumPages: 65536 },
];
const COPIES = 4;
const keep: WebAssembly.Memory[] = [];

console.log(`node ${process.version} ${process.arch}`);
for (const { shared, maximumPages } of CONFIGS) {
  const before = status();
  for (let i = 0; i < COPIES; i++) keep.push(new WebAssembly.Memory({ initial: 256, maximum: maximumPages, shared }));
  const after = status();
  console.log(`shared=${shared} maximum=${(maximumPages * PAGE) / MiB} MiB initial=16 MiB: +${((after.vmMiB - before.vmMiB) / COPIES).toFixed(0)} MiB virtual, +${((after.rssMiB - before.rssMiB) / COPIES).toFixed(1)} MiB RSS per memory`);
}

const memory = new WebAssembly.Memory({ initial: 256, maximum: 32768, shared: true });
const beforeGrow = status();
memory.grow(4096);
const afterGrow = status();
const view = new Uint8Array(memory.buffer);
for (let i = 256 * PAGE; i < view.length; i += 4096) view[i] = 1;
const afterTouch = status();
console.log(`grow +256 MiB (max 2 GiB, shared): +${(afterGrow.vmMiB - beforeGrow.vmMiB).toFixed(0)} MiB virtual, +${(afterGrow.rssMiB - beforeGrow.rssMiB).toFixed(1)} MiB RSS; after touching every page: +${(afterTouch.rssMiB - beforeGrow.rssMiB).toFixed(1)} MiB RSS`);

// Fallback idea: a non-shared memory created at its full size never grows, so its views never detach.
const beforeBig = status();
const big = new WebAssembly.Memory({ initial: 16384, maximum: 16384 });
const afterBig = status();
console.log(`non-shared initial=maximum=1 GiB: +${(afterBig.vmMiB - beforeBig.vmMiB).toFixed(0)} MiB virtual, +${(afterBig.rssMiB - beforeBig.rssMiB).toFixed(1)} MiB RSS (byteLength ${big.buffer.byteLength / MiB} MiB)`);
