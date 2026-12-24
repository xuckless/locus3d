# DLSS

NVIDIA's DLSS draws the scene smaller than it is shown and makes the picture large again, or only smooths its edges. It is one of the choices of `upscaling` in an `Environment`: `{"Dlss": "Quality"}`, or `Whole`, `Balanced`, `Performance`, `UltraPerformance`. `Whole` is DLAA, for the edges alone.

Its SDK is not free software, and may never come under an open source licence. So nothing of it is in this repository, in our builds or in what `locus` fetches: no header, no text of its guide, no bindings made from it. An engine is built with it only by whoever asks for it. Without it, or on a GPU that can't do it, the engine says so once and does the same with `Plain`, which is our own and works on every GPU.

## Building an engine with it

For Linux and Windows, with an NVIDIA RTX GPU and its driver.

1. Read NVIDIA's licence, `LICENSE.txt` in https://github.com/NVIDIA/DLSS. To use the SDK is to accept it, which only an adult can do, and nobody for another.
2. Get that SDK at the version that `dlss_wgpu` wants, by the table in its README: v310.9.1 for `dlss_wgpu` 6. Set `DLSS_SDK` to its directory, as an absolute path.
3. Install the Vulkan SDK or your system's Vulkan headers, and set `VULKAN_SDK` to the directory that has `include` in it. Install clang, which reads the headers.
4. `cargo build --workspace --release --bin locus-engine --features locus-engine/dlss`

Where there is no SDK, `--features locus-engine/dlss,locus-engine/force_disable_dlss` builds the engine as if `dlss` had not been asked for.

## What a project says of it

In `dlss.json` beside its `assets/`, if it wants something else than this:

```json
{ "project": "369ae124-3b44-4508-a5d2-572fdc6e7e43", "updates": false, "rays": false }
```

- `project`: what NVIDIA knows the game by, a UUID. This one is the engine's own; a game that is shipped needs one of its own.
- `updates`: whether the game asks NVIDIA over the network for newer versions of DLSS when it starts. **Off, it does not call anybody.** `dlss_wgpu` would, always; ours in `crates/dlss-wgpu` is changed so that it has to be told. On Linux the driver also starts its own `nvidia-ngx-updater` whenever DLSS begins, which nothing in the SDK's functions turns off. It does nothing unless the machine's owner has set `allow_ngx_updater` in `nvidia-ngx-conf.json` (the chapter NGX of the driver's README); where that is not set we saw it end after 5 ms. So there `updates` alone brings nothing. What the driver does on Windows has not been looked at.
- `rays`: whether DLSS also evens out the light that `rays` bring (its ray reconstruction), in place of our own way.

## What a game that is shipped has to do

In short, and NVIDIA's licence has the last word:

- **Tell NVIDIA before a commercial release**, at https://developer.nvidia.com/sw-notification: who makes and who publishes it, its name, what of the SDK is in it, for what systems, from when, and a link.
- **Name NVIDIA and show its marks**: on the splash screen, in the about box if there is one, and in the credits. How they are used is to be shown to NVIDIA two weeks ahead.
- **Carry along** the library from `rel`, not the one for development, beside the engine: `libnvidia-ngx-dlss.so.310.9.1` or `nvngx_dlss.dll`, and with `rays` also `libnvidia-ngx-dlssd.so.310.9.1` or `nvngx_dlssd.dll`. With it go the notices of section 9.5 and the licences of section 9.6 of `doc/DLSS_Programming_Guide_Release.pdf`.
- **Have terms for its players** that protect NVIDIA's part at least as well as NVIDIA's own licence does. A game under an open source licence can't put that part under it.
- Be something in its own right: the SDK is not to be passed on alone. Not say that NVIDIA stands behind it. Not be for anything on which lives depend. In a cloud, run only with NVIDIA's software for that.

NVIDIA may turn DLSS off in a game where it is badly built in and stays so.

## Packing a game

`locus package` leaves out NVIDIA's libraries that lie in a project, and refuses a game with an engine that was built with `dlss`, unless all of this holds. It says which does not:

- `dlss-notice.txt` lies beside the project's `assets/` and is not empty: the notices and licences named above. It goes into the package, beside the libraries. We can't write it for anybody, as its text is NVIDIA's.
- `project` in `dlss.json` is not the engine's own.

The libraries are those files whose name begins with `libnvidia-ngx-` or `nvngx_`. They are taken from beside the player that `FEATURES=dlss tools/player.sh linux` made: put them there.

It knows such an engine by those libraries, or by a line in the program itself, which every engine built with `dlss` prints when it starts. So one that was built by hand, without `tools/player.sh`, is known too.

## What it costs and brings

Measured by hand on an RTX 5060 with 8 GB, in milliseconds of the GPU for a picture, of them for DLSS in brackets, and in GB that the whole engine holds on the card. Other programs were at work on the machine, so a difference of a fifth means nothing.

| `upscaling` | Forest, 1440p | 40 figures, 4K |
| --- | --- | --- |
| Off, edges `Smooth` | 3.9, 1.9 | 8.2, 1.9 |
| Off, edges `Temporal` | 3.6, 1.9 | 8.3, 2.1 |
| `Plain` `Performance` | 2.8, 1.9 | 5.4, 2.1 |
| `Dlss` `Whole` (DLAA) | 7.3 (3.4), 2.3 | 12.6 (4.4), 2.9 |
| `Dlss` `Quality` | 5.3 (3.2), 2.3 | 8.3 (4.2), 2.4 |
| `Dlss` `Balanced` | 4.9 (3.0), 2.3 | 7.5 (3.8), 2.4 |
| `Dlss` `Performance` | 5.1 (3.0), 2.4 | 11.1 (6.7), 2.9 |
| `Dlss` `UltraPerformance` | 4.6 (2.6), 2.3 | 10.1 (5.5), 2.5 |

A smaller picture spares only what is drawn for each pixel, and our scenes have little of that. So on this GPU DLSS costs about as much as it spares, or more. It is for scenes that are heavier for each pixel. What it always brings is the better edge: thin things such as far trees stay whole, in still pictures; motion has not been compared. `Plain` spares the most; its outlines are clean too, and small things softer. `Performance` and `UltraPerformance` cost more than `Quality` at 4K: NVIDIA has another network for them.

A room with `rays`, at 1440p:

| | Our own way | `rays` by DLSS |
| --- | --- | --- |
| Off, edges `Smooth` | 5.7, 1.3 | |
| `Whole` | 7.9 (2.5), 2.0 | 25.1 (17.2), 3.3 |
| `Quality` | 4.7 (2.2), 1.7 | 13.0 (9.2), 2.1 |
| `Performance` | 4.9 (2.9), 1.5 | 8.6 (6.1), 1.8 |

DLSS makes the light on walls clean where ours leaves faint spots and streaks, and the whole picture then costs two to three times as much. So it is off.

## What it does not do yet

- With fewer pixels than are shown, Bevy 0.20 can't darken corners (`occlusion`) nor draw contact shadows. They are left out then.
- With `rays` by DLSS, what is seen in a mirror is taken to move as the mirror does. It has not been looked at in motion.
- A camera without perspective.
- Windows, a window of its own and the editor's view have not been tried.
