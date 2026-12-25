# Third-party notices

Code copied or ported into this repository is listed here with its source, version and licence text. Cargo dependencies carry their own licences. `tools/player.sh` puts the texts of all that are in a finished game beside its program (`crates/notices`), with this file; those that need more words are listed at the end.

## Copied code

### Parallax bf147518

`crates/editor/code-editor` from `plugins/code-editor` of https://github.com/xuckless/parallax, which ports GPUI Kit (https://github.com/longbridge/gpui-kit). Apache-2.0. Copyright 2026 Syed Ali (xuckless); copyright 2024 - 2026 Longbridge. The editor only; not in shipped games.

### bevy_pbr 0.20.1

How the light is put on in `crates/engine/src/rays/light.wesl` is after `deferred_lighting.wesl` and `environment_map.wesl` of https://github.com/bevyengine/bevy. MIT or Apache-2.0, at your choice; taken under Apache-2.0. In every shipped game but those for Android.

### bevy_ahoy 0.3.0

Steps, the hold to the ground, the ride on platforms and the pushing in `crates/engine/src/character.rs` are after `src/kcc.rs` and `src/dynamics.rs` of https://github.com/janhohenheim/bevy_ahoy, by Jan Hohenheim. MIT or Apache-2.0, at your choice; taken under Apache-2.0. In every shipped game.

### Motion-Matching 57b7250

The numbers of a moment, the search by boxes, the springs, the fading of jumps and how the mesh is held near the character in `crates/engine/src/animation/matching.rs` are after `database.h`, `spring.h` and `controller.cpp` of https://github.com/orangeduck/Motion-Matching, under the MIT licence. Nothing of its data is here. In every shipped game.

> Copyright (c) 2021 Daniel Holden
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

### Fira Sans

`crates/engine/fonts`, regular and bold, as in `bevy_feathers` 0.20.1, from https://github.com/mozilla/Fira. SIL Open Font License 1.1, in [its directory](crates/engine/fonts/LICENSE). Copyright 2012-2015, The Mozilla Foundation and Telefonica S.A. In every shipped game.

## In every shipped game: the script hosts

| What | Version | Licence |
| --- | --- | --- |
| V8, https://v8.dev | 15.8, prebuilt by the `v8` crate | BSD-3-Clause, below |
| What is built into V8, from ICU to the sorting of Python | as in the `v8` crate | their own, each named in `crates/notices/src/built_in.rs` |
| `v8` crate, https://github.com/denoland/rusty_v8 | 158.1.0 | MIT |
| Wasmtime, and in the engine its compiler Cranelift, https://github.com/bytecodealliance/wasmtime | 52.0.1 | Apache-2.0 WITH LLVM-exception |

V8:

> Copyright 2014, the V8 project authors. All rights reserved.
>
> Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:
>
> - Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
> - Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.
> - Neither the name of Google Inc. nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## In every shipped game: navmeshes

navmesh-rs 0.2.6, https://github.com/Tavrin/navmesh-rs, MIT or Apache-2.0: a translation of Recast and Detour, https://github.com/recastnavigation/recastnavigation, under the zlib licence:

> Copyright (c) 2009 Mikko Mononen memon@inside.org
>
> This software is provided 'as-is', without any express or implied warranty. In no event will the authors be held liable for any damages arising from the use of this software.
>
> Permission is granted to anyone to use this software for any purpose, including commercial applications, and to alter it and redistribute it freely, subject to the following restrictions:
>
> 1. The origin of this software must not be misrepresented; you must not claim that you wrote the original software. If you use this software in a product, an acknowledgment in the product documentation would be appreciated but is not required.
> 2. Altered source versions must be plainly marked as such, and must not be misrepresented as being the original software.
> 3. This notice may not be removed or altered from any source distribution.

Which collider becomes which triangles, in `crates/engine/src/nav/ground.rs`, is after `src/collider_to_trimesh.rs` of avian_rerecast 0.7.1, https://github.com/janhohenheim/rerecast, by Jan Hohenheim. MIT or Apache-2.0, at your choice; taken under Apache-2.0.

## In every shipped game: making a small picture large

`crates/engine/src/enlarge.wesl` is after EASU, in `ffx_fsr1.h` of AMD's FidelityFX Super Resolution 1.0, https://github.com/GPUOpen-Effects/FidelityFX-FSR, under the MIT licence:

> Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## In every shipped game: sounds

| What | Version | Licence |
| --- | --- | --- |
| Firewheel, https://github.com/BillyDM/Firewheel, copyright 2024 Billy Messenger | 0.15.0 | MIT or Apache-2.0 |
| firewheel-ircam-hrtf, https://crates.io/crates/firewheel-ircam-hrtf | 0.6.0 | MIT or Apache-2.0 |
| hrtf, https://github.com/mrDIMAS/hrtf, copyright 2020 Dmitry Stepanov | 0.8.1 | MIT |
| claxon and hound, https://github.com/ruuda | 0.4.3, 3.5.1 | Apache-2.0 |
| lewton, https://github.com/RustAudio/lewton, copyright 2016 est31 and contributors | 0.10.2 | MIT or Apache-2.0 |
| ogg, https://github.com/RustAudio/ogg, which lewton brings along | 0.8.0 | BSD-3-Clause, below |
| pulseaudio, https://github.com/colinmarc/pulseaudio-rs, copyright 2023 Colin Marc; on Linux only | 0.3.2 | MIT |

The crate `triple_buffer` that Firewheel asks for is MPL-2.0 and is not used: `crates/triple-buffer` takes its place, written anew without its source.

How a head changes a sound by where it comes from was measured by IRCAM and AKG in the project LISTEN, http://recherche.ircam.fr/equipes/salles/listen/. The measurements are in `firewheel-ircam-hrtf`. They are copyright IRCAM, which permits their use for any purpose, educational, research or commercial, and asks to be named.

ogg:

> Copyright (c) 2016-2017 est31 <MTest31@outlook.com> and contributors  
> Copyright (c) 2002-2015 Xiph.org Foundation
>
> Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:
>
> - Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
>
> - Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.
>
> - Neither the name of the Xiph.org Foundation nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS ``AS IS'' AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL THE FOUNDATION OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## In an engine built with the feature `dlss`

`crates/dlss-wgpu` is dlss_wgpu 6.0.1, https://github.com/bevyengine/dlss_wgpu, MIT or Apache-2.0, at your choice, both beside it. Changed: it asks NVIDIA for updates only when it is told to, and the messages of its errors are our own. It holds nothing of NVIDIA's SDK, which has its own licence: `crates/engine/DLSS.md`.

## In the engine: the cooker and the compilers of scripts

Not in finished games.

| What | Version | Licence |
| --- | --- | --- |
| wit-component, https://github.com/bytecodealliance/wasm-tools | 0.264.0 | Apache-2.0 WITH LLVM-exception, Apache-2.0 or MIT |
| swc (`swc_ts_fast_strip`, `swc_common`), https://github.com/swc-project/swc | 62.0.0, 28.0.0 | Apache-2.0 |
| meshoptimizer, https://github.com/zeux/meshoptimizer, in the `meshopt` crate | 1.3, 0.7.0 | MIT, below; the crate MIT or Apache-2.0 |
| ctt, https://github.com/cwfitzgerald/ctt | 0.7.0 | MIT, Apache-2.0 or Zlib |
| BC7F from Basis Universal, https://github.com/BinomialLLC/basis_universal, copyright 2019-2026 Binomial LLC, in `ctt-bc7f` | 0.7.0 | Apache-2.0 |
| astcenc, https://github.com/ARM-software/astc-encoder, copyright 2011-2026 Arm Limited, in `ctt-astcenc` | 0.7.0 | Apache-2.0 |
| Zstandard, https://github.com/facebook/zstd, copyright Meta Platforms, Inc. and affiliates, which ctt brings along, in `zstd-sys` | 1.6.0 | BSD-3-Clause (its other choice, GPL-2.0, is not taken) |
| bevy_mikktspace, from https://github.com/mmikk/MikkTSpace, copyright 2011 Morten S. Mikkelsen | 1.0.0 | Zlib, and MIT or Apache-2.0 |

meshoptimizer:

> Copyright (c) 2016-2026 Arseny Kapoulkine
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
