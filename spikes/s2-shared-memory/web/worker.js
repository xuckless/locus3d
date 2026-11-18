// Worker side: owns the primary instance (runs data init and engine_init) and executes commands from main.
import { instantiate, readAbi, runtimeGlobals } from './runtime.js';

/** @type {any} */
let wasm = null;

/** Command table: name -> handler(args) -> reply payload. Handlers that loop return only when main says Stop. */
const COMMANDS = {
  init: async ({ module, memory }) => {
    wasm = await instantiate(module, memory, 'worker');
    wasm.engine_init();
    wasm.scene_tick(0);
    return { abi: readAbi(wasm), globals: runtimeGlobals(wasm), tlsSentinelAddr: wasm.tls_sentinel_addr() };
  },
  s2: ({ n }) => ({ sum: wasm.s2_transform(n) }),
  tlsBump: () => ({ value: wasm.tls_sentinel_bump(), addr: wasm.tls_sentinel_addr(), packageValue: wasm.package_tls_sentinel_bump(), packageAddr: wasm.package_tls_sentinel_addr() }),
  run: ({ firstGen }) => ({ nextGen: wasm.scene_run(firstGen) }),
  allocRun: ({ seed }) => ({ errors: wasm.alloc_run(seed) }),
  grow: ({ delta }) => ({ previousPages: wasm.memory_grow_pages(delta), pages: wasm.memory_pages() }),
  poke: ({ addr, value }) => { wasm.poke_u32(addr, value); return {}; },
  peek: ({ addr }) => ({ value: wasm.peek_u32(addr) }),
};

self.onmessage = async ({ data: { id, cmd, args } }) => {
  try {
    self.postMessage({ id, ok: true, value: await COMMANDS[cmd](args) });
  } catch (e) {
    self.postMessage({ id, ok: false, error: String(e && e.stack || e) });
  }
};
