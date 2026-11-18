// Instantiates both engine variants from dist/ in node (stub imports, matching memory kind), runs engine_init and checks
// `locus_version`; exits non-zero on failure. Browser behaviour is covered by pnpm test:runtime and test:visual.
import { readFile } from "node:fs/promises";
import { basename } from "node:path";
import { VARIANTS } from "../js/src/runtime/generated/build.js";

/** build variant -> whether its memory import is shared (see the VARIANTS table in tools/build.sh). */
const SHARED = { shared: true, single: false };

for (const [name, shared] of Object.entries(SHARED)) {
  const { url, initialPages, maximumPages } = VARIANTS[name];
  const file = basename(url.pathname);
  const module = await WebAssembly.compile(await readFile(url));
  const imports = { env: { memory: new WebAssembly.Memory({ initial: initialPages, maximum: maximumPages, shared }) } };
  for (const imp of WebAssembly.Module.imports(module)) {
    if (imp.kind !== "function") continue;
    imports[imp.module] ??= {};
    imports[imp.module][imp.name] = () => { throw new Error(`smoke test: unexpected call to ${imp.module}.${imp.name}`); };
  }
  const { exports } = await WebAssembly.instantiate(module, imports);
  exports.engine_init();
  const packed = exports.locus_version();
  const version = `${Math.floor(packed / 10000)}.${Math.floor(packed / 100) % 100}.${packed % 100}`;
  console.log(`${file}: locus_version() = ${packed} (${version}), shared memory: ${shared}`);
  if (packed !== 1) throw new Error(`${file}: expected packed version 1 (0.0.1), got ${packed}`);
}
