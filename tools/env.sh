# Puts the project-local toolchain (odin, wasm-ld, wasm-opt) on PATH. Source it; do not execute it.
_L3D_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]:-${(%):-%x}}")/.." && pwd)"
export L3D_ROOT="$_L3D_ROOT"
export ODIN_ROOT="$L3D_ROOT/tools/toolchain/odin"
export PATH="$ODIN_ROOT:$L3D_ROOT/tools/toolchain/llvm/bin:$L3D_ROOT/tools/toolchain/binaryen/bin:$PATH"
unset _L3D_ROOT
