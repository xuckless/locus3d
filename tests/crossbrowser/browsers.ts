// The declared browser table: every browser the cross-browser runner can drive, how it is launched and on which machine.
import { homedir } from 'node:os';

/** `local`: driven from this machine. `ssh`: the collector runs on `sshHost` (see README). */
export type Host = { kind: 'local' } | { kind: 'ssh'; sshHost: string; remoteDir: string; nodeBin: string };

export interface BrowserSpec {
  id: string;
  label: string;
  host: Host;
  /** `spawn`: the runner starts the driver (executable and args, {port} is replaced; `~` expands on the machine running it) and kills it by PID. `attach`: a driver the owner already runs, reached from the host's own machine at `url`; the runner only creates and deletes sessions on it and never starts or kills it. */
  driver: { kind: 'spawn'; command: string; args: readonly string[] } | { kind: 'attach'; url: string };
  /** W3C capabilities (alwaysMatch). Prefs are set here only, never in a real profile: drivers create a throwaway one. */
  capabilities: Record<string, unknown>;
  /** What the row exists to learn, shown in the README. */
  note: string;
}

const GECKODRIVER = { kind: 'spawn', command: 'tools/toolchain/geckodriver/geckodriver', args: ['--port', '{port}'] } as const;
const MAC: Host = { kind: 'ssh', sshHost: 'pixl-mac', remoteDir: '~/locus3d-xbrowser', nodeBin: '~/.local/node/bin/node' };

/** The one pref that switches WebGPU on in Firefox on Linux (gfx.webgpu.ignore-blocklist alone does nothing and is not needed); the rows without them show what users get by default. */
export const WEBGPU_PREFS = { 'dom.webgpu.enabled': true } as const;

const gecko = (binary: string, prefs: Record<string, string | number | boolean>): Record<string, unknown> => ({
  browserName: 'firefox',
  'moz:firefoxOptions': { binary: binary.replace(/^~/, homedir()), args: ['-headless'], prefs },
});

export const BROWSERS: readonly BrowserSpec[] = [
  { id: 'firefox', label: 'Firefox (stock, default prefs)', host: { kind: 'local' }, driver: GECKODRIVER, capabilities: gecko('firefox', {}), note: 'what a Linux Firefox user gets' },
  { id: 'firefox-webgpu', label: 'Firefox (stock, WebGPU prefs)', host: { kind: 'local' }, driver: GECKODRIVER, capabilities: gecko('firefox', WEBGPU_PREFS), note: 'same, with the prefs needed for WebGPU' },
  { id: 'zen', label: 'Zen (Firefox fork, default prefs)', host: { kind: 'local' }, driver: GECKODRIVER, capabilities: gecko('~/Applications/zen/zen', {}), note: 'Firefox fork as shipped' },
  { id: 'zen-webgpu', label: 'Zen (WebGPU prefs)', host: { kind: 'local' }, driver: GECKODRIVER, capabilities: gecko('~/Applications/zen/zen', WEBGPU_PREFS), note: 'same, with the prefs needed for WebGPU' },
  { id: 'safari', label: 'Safari (macOS)', host: MAC, driver: { kind: 'attach', url: 'http://localhost:4795' }, capabilities: { browserName: 'safari' }, note: 'owner runs `safaridriver -p 4795` in their GUI session; we only create sessions on it' },
];
