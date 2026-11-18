# Cross-browser results, 2026-11-17

Produced by `pnpm test:crossbrowser` (README.md). Host: Fedora x86_64, headless, throwaway profiles. Columns: `firefox` = stock Firefox 160.0 (default prefs); `firefox-webgpu` = same with `dom.webgpu.enabled=true`; `zen` / `zen-webgpu` = Zen 1.21.16b (Gecko 154, UA `rv:154.0`) likewise; `safari` = Safari 27.3 on macOS 27.3 arm64 (host `pixl-mac`). Statuses: pass, FAIL, unsupported (feature absent), blocked (could not run). Raw: `out/results.json` (gitignored).

## Matrix

Capability probe (`probe:isolated` = served with COOP+COEP, `probe:plain` = without):

| probe | firefox | firefox-webgpu | zen | zen-webgpu | safari |
|---|---|---|---|---|---|
| crossOriginIsolated (isolated page) | pass | pass | pass | pass | blocked |
| SharedArrayBuffer (isolated / plain page) | pass / unsupported | pass / unsupported | pass / unsupported | pass / unsupported | blocked |
| shared WebAssembly.Memory, max 65536 pages (4 GiB) | pass | pass | pass | pass | blocked |
| shared Memory postMessage'd to a Worker (isolated / plain) | pass / unsupported | pass / unsupported | pass / unsupported | pass / unsupported | blocked |
| Atomics.waitAsync (main and worker) | pass | pass | pass | pass | blocked |
| memory.toResizableBuffer (grows with memory) | pass | pass | pass | pass | blocked |
| OffscreenCanvas + transferControlToOffscreen | pass | pass | pass | pass | blocked |
| navigator.gpu main / worker | unsupported | pass | unsupported | pass | blocked |
| requestAdapter + requestDevice main / worker | unsupported | pass | unsupported | pass | blocked |
| WebGPU context on canvas / on worker OffscreenCanvas | unsupported | pass | unsupported | pass | blocked |
| WebGL2 on main / on worker OffscreenCanvas | pass | pass | pass | pass | blocked |

Checks on pages:

| check | firefox | firefox-webgpu | zen | zen-webgpu | safari |
|---|---|---|---|---|---|
| s1 Odin+WebGPU triangle in Worker (pixels via WebDriver element screenshot) | FAIL | pass | FAIL | pass | blocked |
| s2 s2s3 / oob (debug+speed), s5 | pass | pass | pass | pass | blocked |
| s2 negative controls alloc, sharedstack (hazard reproduced) | pass | pass | pass | pass | blocked |
| rt boot worker-shared | FAIL | pass | FAIL | pass | blocked |
| rt boot main-single | FAIL | pass | FAIL | pass | blocked |
| rt boot-failure (init rejects without WebGPU), both modes | pass | unsupported (has WebGPU) | pass | unsupported (has WebGPU) | blocked |
| rt frame-commit protocol + live and bypass controls | pass | pass | pass | pass | blocked |
| visual triangle-basic (worker-shared) vs three.js same browser | FAIL | pass | FAIL | pass | blocked |
| visual triangle-basic-fallback (main-single) vs three.js same browser | FAIL | pass | FAIL | pass | blocked |
| both visual scenes vs the Chromium reference PNG (<= 0.1 % pixels differ) | - | pass | - | pass | - |

`probe:isolated` rows other than the table above (secureContext, userAgent) all pass. In the plain (non-isolated) probe the same GPU / WebGL2 / OffscreenCanvas / toResizableBuffer rows give the same result as in the isolated one; only SharedArrayBuffer, crossOriginIsolated and the shared-memory postMessage differ (unsupported, expected).

## Prefs needed (Firefox family, Linux)

- WebGPU: exactly `dom.webgpu.enabled = true`. `gfx.webgpu.ignore-blocklist` alone does nothing and is not needed on top. Default Firefox 160 and Zen 1.21.16b on Linux: `navigator.gpu` is `undefined` on main and in workers (no adapter to request). With the pref, `requestAdapter()`/`requestDevice()` work on main and in a Worker, `getContext('webgpu')` works on an OffscreenCanvas in a Worker, preferred format `bgra8unorm`, 14 features; Firefox returns empty adapter info strings (vendor/architecture), so the adapter cannot be classified as real GPU or software from the page.
- Nothing else: SharedArrayBuffer, shared Memory with a 4 GiB maximum, `Atomics.waitAsync`, `toResizableBuffer`, OffscreenCanvas and module Workers all work out of the box once the page is cross-origin isolated.

## Failures: root cause and implication

1. **`firefox` / `zen` (default prefs): s1, rt:boot (both modes), both visual scenes.** Cause: missing API, not our bug. WebGPU is off by default in Firefox on Linux (the visual harness reports `WebGPU is not available (CreateInstance returned nil)`; S1 worker posts `started` but never draws, white canvas; `rt:boot` pages reject at engine init). The designed failure path works: `rt:boot-failure` passes in both modes, i.e. `init()` rejects with a message instead of hanging. Implication: Firefox/Linux users get no engine until Firefox enables WebGPU there; the WebGL2 backend behind the RHI is the only way to serve them (WebGL2 works on main and in worker OffscreenCanvas, so a worker-hosted WebGL2 backend is feasible). Three's own `WebGPURenderer` falls back to WebGL2 in these browsers (the `visual:*:three` rows pass), so the drop-in claim needs that backend. Re-check on Windows/macOS Firefox, where WebGPU is on by default per Mozilla (not tested: no such machine).
2. **Not a browser failure, a test-page quirk (our code, not fixed here):** `tests/runtime/page/main.ts` publishes `e.stack ?? e.message`; Firefox's `stack` has no message line, so `rt:boot` failures show only frames. Tracked in TODO.md.
3. **Safari (all rows blocked), not a test result.** First attempt: `/usr/bin/safaridriver` spawned over ssh exited with "not configured correctly or you need to authenticate" (Remote Automation off; the ssh user `pixlbot` has no GUI session, the console belongs to the owner). Second attempt (runner now attaches to the owner's `safaridriver -p 4795`, see README): `GET /status` answers `{"ready":true}` from the Mac, Safari 27.3 is running in the owner's session, but every `POST /session` (runner and by hand, 100 s timeout, retried over about 6 minutes) fails with `session not created: The session timed out while connecting to a Safari instance. The following asynchronous operation timed out: Request creation of a new automation session`. No session was ever created, so nothing leaked. Cause is on the Mac side, not in our code: Safari does not pick up the automation request (typical reasons: Develop > Developer Settings > "Allow Remote Automation" is off for the owner's Safari, or an authorization prompt is waiting in the owner's session, or Safari is not frontmost-launchable from that session). Owner action: check that setting and any prompt, then `pnpm test:crossbrowser safari`; the runner needs no change. Until then Safari support is unknown, not "unsupported". Things worth watching when it runs: shared `WebAssembly.Memory` maximum (the spike README flags iOS/Safari limits), `toResizableBuffer` (newer feature), module Workers, WebGPU in Workers, `Atomics.waitAsync`, and the device-pixel screenshot scaling (handled in `evaluate.ts`, untested on real Safari output).

## What was not tested

- Safari (blocked above), hence also the Safari-specific questions: does `main-single` work there, does it need to?
- Chrome on macOS (Metal): skipped; no webdriver for it is installed on the Mac and driving it needs a different driver than the two implemented.
- Firefox/Zen on Windows or macOS; Firefox Nightly; non-headless runs; mobile browsers.
- S2 stress duration: the spike scenarios run with their built-in durations (all nine scenario runs completed); `frame-commit` ran 3000 ms instead of the 4000 ms default.
- Whether Firefox's WebGPU adapter here is hardware or software (adapter info is empty).

## Notes on the runner

- Pixel capture: S1 and the visual scenes use the WebDriver element screenshot of the canvas (worked in Firefox for WebGPU canvases, including OffscreenCanvas transferred to a Worker); an in-page readback is not possible for a transferred canvas, and the screenshot size is asserted so a clipped canvas cannot pass.
- The spike's negative controls (`alloc`, `sharedstack`) hang or race; the runner treats a page hang as "hazard reproduced" and kills the driver process group by PID.
- A Zen quirk worth knowing: its headless window is narrower than the requested rect unless made large (the runner asks for 1400x1000).
