# tools/

Scripts for setting up and building the project: `install-toolchain.sh` (pinned Odin, wasm-ld, wasm-opt into the gitignored `toolchain/`), `env.sh` (puts them on PATH), `fetch-ref.sh` (pinned three and wamr3d into `ref/`), `build.sh` (produces `dist/locus3d.wasm`), `smoke-wasm.mjs` (instantiates it in node). Versions are pinned at the top of each script.
