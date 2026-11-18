// Minimal W3C WebDriver (classic) client over plain HTTP; works with geckodriver and safaridriver. Needs only node (no deps), runs on both machines.

export interface Session { id: string; capabilities: Record<string, unknown> }

/** A hung page (wasm livelock) must not hang the runner: every command is bounded. */
const COMMAND_TIMEOUT_MS = 60_000;

type WdResponse = { value: unknown };

/** One WebDriver command: throws with the driver's error text so failures carry the real message. */
const call = async (base: string, method: 'GET' | 'POST' | 'DELETE', path: string, body?: unknown): Promise<unknown> => {
  const res = await fetch(`${base}${path}`, { method, headers: { 'content-type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body), signal: AbortSignal.timeout(COMMAND_TIMEOUT_MS) });
  const json = (await res.json()) as WdResponse;
  if (!res.ok) {
    const v = json.value as { error?: string; message?: string };
    throw new Error(`webdriver ${method} ${path}: ${v.error}: ${v.message}`);
  }
  return json.value;
};

/** Polls until the driver answers /status (it is a freshly spawned process); gives up early when the process has exited (e.g. safaridriver not enabled). */
export const waitForDriver = async (base: string, hasExited: () => boolean, timeoutMs = 15000): Promise<void> => {
  const start = Date.now();
  for (;;) {
    try { await call(base, 'GET', '/status'); return; } catch (e) {
      if (hasExited() || Date.now() - start > timeoutMs) throw new Error(`driver at ${base} did not answer${hasExited() ? ' (process exited)' : ''}: ${String(e)}`);
      await new Promise((r) => setTimeout(r, 200));
    }
  }
};

export const newSession = async (base: string, alwaysMatch: Record<string, unknown>): Promise<Session> => {
  const v = (await call(base, 'POST', '/session', { capabilities: { alwaysMatch } })) as { sessionId: string; capabilities: Record<string, unknown> };
  return { id: v.sessionId, capabilities: v.capabilities };
};

/** Command set bound to one session. */
export const driverFor = (base: string, s: Session) => {
  const url = (p: string) => `/session/${s.id}${p}`;
  return {
    navigate: (to: string) => call(base, 'POST', url('/url'), { url: to }),
    /** Runs `body` as a function body in the page and returns its value (JSON-serialisable). */
    execute: (body: string) => call(base, 'POST', url('/execute/sync'), { script: body, args: [] }),
    /** Base64 PNG of the element matching a CSS selector. */
    elementScreenshot: async (selector: string): Promise<string> => {
      const el = (await call(base, 'POST', url('/element'), { using: 'css selector', value: selector })) as Record<string, string>;
      const id = Object.values(el)[0];
      return (await call(base, 'GET', url(`/element/${id}/screenshot`))) as string;
    },
    pageScreenshot: async (): Promise<string> => (await call(base, 'GET', url('/screenshot'))) as string,
    setWindowRect: (width: number, height: number) => call(base, 'POST', url('/window/rect'), { width, height }),
    quit: () => call(base, 'DELETE', url('')),
  };
};

export type Driver = ReturnType<typeof driverFor>;
