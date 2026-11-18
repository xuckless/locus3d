# Cross-browser runner

Manual pre-release tool (not CI): drives real Firefox-family browsers (geckodriver, started by the runner) and Safari (an already-running safaridriver, reached over ssh) through the same pages and reports a check x browser matrix. Latest results and analysis: `RESULTS.md`.

```
tests/crossbrowser/fetch-geckodriver.sh        # once: pinned geckodriver into tools/toolchain/geckodriver/ (no sudo)
pnpm test:crossbrowser                         # every browser, every check
pnpm test:crossbrowser firefox-webgpu zen-webgpu           # chosen browsers (ids from browsers.ts)
pnpm test:crossbrowser safari --checks=probe:,s1           # chosen checks (id prefixes from checks.ts)
```

Output: the matrix on stdout, plus `out/matrix.md` and `out/results.json` (gitignored). Exit code 1 on any `fail` or `blocked`.

## How it works

`run.ts` -> per browser, `collect.ts` runs on the machine that owns the browser (here: `node`, over ssh for the Mac). It serves the pages itself on `localhost` (two servers: with and without COOP/COEP), starts a fresh driver per check, loads the page, polls `doneExpr`, reads `readExpr` (and optionally an element screenshot), then kills the driver process group by PID. `evaluate.ts` turns the raw result into verdict rows on the caller's side. Statuses: `pass`, `fail`, `unsupported` (feature absent), `blocked` (driver or session could not start).

- `browsers.ts`: browser table (id, launch, local vs ssh, capabilities and prefs).
- `checks.ts`: check table (page URL, isolation, how the result is read).
- `evaluate.ts`: verdict per check; `pages/probe.html`: the capability probe; `build-pages.ts`: static build of the `tests/runtime` and `tests/visual` pages (needs `tools/build.sh` first for fresh wasm).
- Safety: drivers always create a throwaway profile; the real `~/.zen` / `~/.mozilla` are never touched; only processes this tool started are killed, by PID.

## Checks

| id | page | read as |
|---|---|---|
| `probe:isolated`, `probe:plain` | `pages/probe.html` (with / without COOP+COEP) | `window.__result.probes` |
| `s1` | `spikes/s1-wgpu-worker/index.html` | worker status via `body.dataset.worker`; pixels via **WebDriver element screenshot** of `#canvas` (an in-page readback of a canvas whose control was transferred to a worker is not possible) |
| `s2:<scenario>:<wasm>` | `spikes/s2-shared-memory/index.html?scenario=..&wasm=..` | `window.__result` (same entries as the spike's `check.ts`); `alloc` and `sharedstack` are negative controls (a page hang counts as the hazard reproduced) |
| `rt:boot:*`, `rt:frame-commit:*` | built `tests/runtime/page` | `window.__result`, verdict conditions mirror `tests/runtime/run.ts` |
| `visual:<scene>:<lib>` | built `tests/visual/page` | `window.__harness` + element screenshot of `canvas`; locus3d diffed against three.js in the same browser and, if present, against `tests/visual/out/*.reference.three.png` |

## Browsers

| id | what | where |
|---|---|---|
| `firefox`, `firefox-webgpu` | stock `firefox` from PATH, default prefs / with `dom.webgpu.enabled` | local, geckodriver `-headless` |
| `zen`, `zen-webgpu` | `~/Applications/zen/zen`, same two pref sets | local, geckodriver `-headless` |
| `safari` | Safari via `/usr/bin/safaridriver` | ssh host `pixl-mac`, files rsynced to `~/locus3d-xbrowser/` (nothing else is touched; no sudo, no installs) |
| `safari` | Safari, attached to the owner's already-running `safaridriver -p 4795` | ssh host `pixl-mac`; the collector runs on the Mac and reaches the driver at `http://localhost:4795` (declared in `browsers.ts`: `driver: { kind: 'attach', url }`). Files rsynced to `~/locus3d-xbrowser/` (nothing else is touched; no sudo, no installs) |

Safari prerequisites (owner): Safari with Develop > Developer Settings > "Allow Remote Automation" on, and `safaridriver -p 4795` running in the owner's own GUI session (it must run as the user whose Safari is driven; the ssh user only talks to it on `localhost:4795` from the Mac). The runner never starts or kills it: it creates one session per check and always deletes it (retrying a hung delete; a session that cannot be deleted is printed as `LEAKED SESSIONS`). Safari allows one automation session at a time, so checks run sequentially. If `/status` answers but session creation times out ("The session timed out while connecting to a Safari instance"), Safari did not accept automation (setting off, or a prompt waiting in the owner's session): the column is `blocked`.

Safari element screenshots are in device pixels (Retina: 2x); the collector records `window.devicePixelRatio` and `evaluate.ts` box-averages a capture back to CSS pixels when its width is exactly CSS width x dpr. Run the hazard controls (`s2:alloc`, `s2:sharedstack`) last; a hung page is recovered by deleting the session (bounded retries).
