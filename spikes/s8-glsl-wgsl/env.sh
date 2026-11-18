# Source to use the project-local Rust toolchain (never touches ~/.cargo or ~/.rustup).
R="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/../../tools/toolchain/rust" && pwd)"
export RUSTUP_HOME="$R/rustup" CARGO_HOME="$R/cargo"
export PATH="$CARGO_HOME/bin:$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")/../../tools/toolchain/binaryen/bin" && pwd):$PATH"
