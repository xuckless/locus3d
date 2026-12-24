# DLSS

NVIDIA's DLSS draws the scene smaller than it is shown and makes the picture large again, or only smooths its edges. It is one of the choices of `upscaling` in an `Environment`: `{"Dlss": "Quality"}`, or `Whole`, `Balanced`, `Performance`, `UltraPerformance`. `Whole` is DLAA, for the edges alone.

Its SDK is not free software. So nothing of it is in this repository, in our builds or in what `locus` fetches, and an engine is built with it only by whoever asks for it. Without it, or on a GPU that can't do it, the engine says so once and does the same with `Plain`, which is our own and works on every GPU.

## Building an engine with it

For Linux and Windows, with an NVIDIA RTX GPU and its driver.

1. Read NVIDIA's licence, `LICENSE.txt` in https://github.com/NVIDIA/DLSS. To use the SDK is to accept it, which nobody can do for you.
2. Get that SDK at the version that `dlss_wgpu` wants, by the table in its README: v310.9.1 for `dlss_wgpu` 6. Set `DLSS_SDK` to its directory, as an absolute path.
3. Install the Vulkan SDK or your system's Vulkan headers, and set `VULKAN_SDK` to the directory that has `include` in it. Install clang, which reads the headers.
4. `cargo build --workspace --release --bin locus-engine --features locus-engine/dlss`

Where there is no SDK, `--features locus-engine/dlss,locus-engine/force_disable_dlss` builds the engine as if `dlss` had not been asked for.

## What a game that is sold or given away has to carry along

By the README of `dlss_wgpu`; NVIDIA's licence has the last word.

- Beside the engine: `nvngx_dlss.dll` from `lib/Windows_x86_64/rel`, or `libnvidia-ngx-dlss.so.310.9.1` from `lib/Linux_x86_64/rel`. Those in `rel`, not those for development.
- The copyright and licence texts of section 9.5 of `doc/DLSS_Programming_Guide_Release.pdf`.
- The game's own id in place of the engine's, in `project` of `src/upscale.rs`, as the programming guide has it.

When it starts, DLSS asks NVIDIA over the network for newer versions of itself. A game's players may want to know.

## What it does not do yet

- It has not run with the SDK: until now the code was built and run against a stand-in with the same functions.
- Ray reconstruction, NVIDIA's denoiser for `rays`. Those have a denoiser of our own.
- With fewer pixels than are shown, Bevy 0.20 can't darken corners (`occlusion`) nor draw contact shadows. They are left out then.
- A camera without perspective.
