# Spike: a Bevy engine process inside a Parallax editor

**Go, on NVIDIA, Linux and Wayland.** A Parallax app with docked panels shows a Bevy 0.20.1 engine that runs as its own
process. Frames cross as dmabufs through `LiveImage`, with one GPU copy and none on the CPU. Parallax needed no change
and the crates.io versions (0.10.1) were enough. AMD and Intel are not tried and could fail (see "Not proven").

![Glass toolbar over the running scene](shots/toolbar-over-scene.png)

## Run it

```sh
CARGO_BUILD_JOBS=8 cargo build            # both binaries: the editor starts the engine beside it
target/debug/viewport-editor              # opens on your desktop
./drive.py out wait 5 move 660 660 down up wait 0.5 shot picked kill wait 1 shot dead   # no window on the desktop
cargo nextest run
```

`drive.py` runs the editor in a headless Mutter on the real GPU, plays pointer input to it and takes screenshots. It
stands in for `cargo parallax shot`, whose Weston draws in software (docs/cli-shot.md) and so can't show this path.

## How it works

| Part | Job |
|---|---|
| `wire` | Typed messages (JSON) on a `SOCK_SEQPACKET` socketpair, buffers' descriptors beside them. The engine's end is its stdin |
| `engine/dmabuf.rs` | A VkImage with a DRM format modifier of one plane, exported, wrapped as a wgpu 30 texture |
| `engine/ring.rs` | Four buffers, each `Free`, `Finishing` or `Lent`; every transition is a row |
| `engine/export.rs` | Copies the frame into a free buffer, waits for the GPU on its own thread, tells the editor |
| `editor/engine.rs` | Starts the process, shows its frames, gives buffers back when `LiveImage` drops its hold, reports the end |
| `editor/viewport.rs` | The panel: picture, input, toolbar, restart |

- `raw_vulkan_init` is not needed: wgpu 30 has `VULKAN_EXTERNAL_MEMORY_DMA_BUF`, and Bevy's default settings turn on
  every feature the GPU has. `ash` is, as wgpu-hal can import a dmabuf but not make one.
- A resize makes a new ring with a new number, and frames of the old one are dropped. The last picture stays at its own
  pixel size until the new one comes, so it is cut or leaves a margin and is never stretched.
- The engine quits when the socket closes, so it does not outlive the editor.
- `PipelinedRenderingPlugin` is off, as it shows each frame one frame later.

## What was seen to work

Run in headless Mutter 50.6 on the RTX 5060 (driver 620.85.02), judged from screenshots.

| Check | Result |
|---|---|
| Lit, animated scene in the panel | Yes, upright, at one picture pixel to a screen pixel |
| Resize by dragging a dock, and by the window's maximise | Not stretched, no crash. 1,795 rings in about 30 s of dragging, no growth in descriptors or GPU memory |
| Drag orbits, wheel zooms, click picks a cube | Yes; the cube glows and the Inspector names it |
| Glass toolbar over the 3D | Yes, it blurs and tints what is behind it |
| Engine killed with SIGKILL | The panel says "It ended with signal: 9 (SIGKILL)"; the editor runs on |
| Restart button | A new process, picture and picking again |
| Engine frozen (SIGSTOP) | The editor stays usable, but **does not notice**: the last frame just stays |

## Numbers

Release build, RTX 5060, on a machine busy with other builds (load about 16 to 20). A virtual pointer moved 125 times a
second for 20 s (15 s in the last row) with the button down. Milliseconds: median / 95th percentile / worst.

| Viewport | Engine rate | Input sent to frame in `LiveImage` | Finishing the frame |
|---|---|---|---|
| 980 x 768 | 60 Hz | 11.7 / 19.0 / 23.3 | 0.53 / 1.8 / 3.1 |
| 980 x 768 | 120 Hz | 6.7 / 10.9 / 15.8 | 0.51 / 1.8 / 3.2 |
| 980 x 768 | 240 Hz | 5.0 / 7.2 / 10.4 | 0.50 / 1.9 / 4.6 |
| 3420 x 2028 | 60 Hz | 12.5 / 19.8 / 22.9 | 1.1 / 2.5 / 4.1 |

- **Input**: from the editor queuing the message to just after `LiveImage::show` of the first frame that names it. The
  first three inputs are left out, as the engine was still starting. The compositor and the screen come on top and were
  **not** measured. Most of it is waiting for the engine's next tick, so the engine's rate is what to tune.
- **Finishing**: from submitting the copy until the wait for the GPU returns, so it includes what was left of the frame's
  own drawing. It is on its own thread and does not hold up the next frame. The first 120 frames are left out. The scene
  is small: a heavy one will take as long as its GPU time.
- **CPU** at 60 Hz: editor about 4% of a core, engine about 33%.
- **Buffers**: with three, 194 of about 900 frames found none free (debug build). With four, none to one per run.

To repeat: `RUST_LOG=warn,measure=debug PROFILE=release VIEWPORT_HZ=120 ./drive.py out wait 4 move 690 400 down jitter 20
up`, then read the `input_us` and `finish_us` lines of `out/editor.log`. `VIEWPORT_SCREEN=3840x2160` sets the screen.

## Not proven, or wrong

- **Other GPUs.** One NVIDIA card only. Neither side hands the image over between queue families
  (`VK_QUEUE_FAMILY_FOREIGN_EXT`), which Vulkan asks for. NVIDIA does not mind; others may. No Vulkan validation layer
  is installed here, so nothing checked this.
- **Two GPUs.** Nothing makes the engine pick the editor's GPU.
- **A real desktop session, fractional scale, X11, Windows, macOS, Android.** Not run. `from_dmabuf` is Linux only.
- **A hung engine** needs a heartbeat, or a time limit on frames, before the editor can offer a restart.
- **Engine memory** (RSS) grew from 580 to 692 MB during the 40 s that held the resize test, and levelled off at about
  595 MB without resizing. The cause was not looked for.
- **A drag that leaves the panel** stops orbiting until it comes back: the panel hears moves only over itself.
- Why three buffers are too few was not traced. The engine's timer and the screen are not in step, which may be all.
- An early version of `drive.py` ran on the desktop's own runtime directory and started a second document portal there.
  The desktop's `/run/user/1000/doc` mount was gone afterwards. The script now has a directory and a bus of its own.

## Changes for Parallax

None is needed for the go. In order of worth:

1. **Take over the image properly.** `import` in `wgpu_renderer/live_image/dmabuf.rs` wraps the image as already in
   `RESOURCE` state, with no barrier. Before the first sampling, record one with `srcQueueFamilyIndex =
   VK_QUEUE_FAMILY_FOREIGN_EXT`, the renderer's family as destination and `SHADER_READ_ONLY_OPTIMAL` as new layout, and
   state in `from_dmabuf`'s docs the layout the writer must release it in. Our engine then adds the matching release.
   Do this before trying AMD or Intel.
2. **Keep imports.** Each frame makes a new VkImage and imports its memory again (already in known-gaps.md). Let the app
   name a buffer, and keep the texture while that name lives. The cost was not measured apart; the whole editor is at 4%.
3. **Take a fence.** An optional `sync_file` descriptor in `LiveImageDmabuf`, waited on by the GPU before sampling, would
   save the engine's wait: 0.5 to 1.1 ms here, more for a heavy scene.
