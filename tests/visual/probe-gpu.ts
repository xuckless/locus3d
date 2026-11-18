// Probes which headless Chromium launch-flag sets give a WebGPU adapter and WebGL2; run to (re)decide CI flags.
import { chromium } from '@playwright/test';

interface Candidate {
  name: string;
  channel?: 'chromium';
  args: string[];
  env?: Record<string, string>;
}

const LVP = '/usr/share/vulkan/icd.d/lvp_icd.x86_64.json';

const candidates: Candidate[] = [
  { name: 'shell-default', args: [] },
  { name: 'shell-unsafe-webgpu', args: ['--enable-unsafe-webgpu'] },
  { name: 'shell-unsafe-webgpu+vulkan', args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan'] },
  { name: 'shell-unsafe-webgpu+vulkan+angle-vulkan', args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan'] },
  { name: 'shell-unsafe-webgpu+swiftshader-webgpu', args: ['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader'] },
  { name: 'shell-unsafe-webgpu+lavapipe-env', args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan'], env: { VK_ICD_FILENAMES: LVP } },
  { name: 'shell-unsafe-webgpu+angle-swiftshader', args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] },
  { name: 'newheadless-default', channel: 'chromium', args: [] },
  { name: 'newheadless-unsafe-webgpu', channel: 'chromium', args: ['--enable-unsafe-webgpu'] },
  { name: 'newheadless-unsafe-webgpu+vulkan', channel: 'chromium', args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan'] },
  { name: 'newheadless-unsafe-webgpu+vulkan+angle-vulkan', channel: 'chromium', args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan'] },
  { name: 'newheadless-unsafe-webgpu+vulkan+angle-vulkan+lavapipe', channel: 'chromium', args: ['--enable-unsafe-webgpu', '--enable-features=Vulkan', '--use-angle=vulkan'], env: { VK_ICD_FILENAMES: LVP } },
  { name: 'newheadless-unsafe-webgpu+swiftshader-webgpu', channel: 'chromium', args: ['--enable-unsafe-webgpu', '--use-webgpu-adapter=swiftshader'] },
  { name: 'newheadless-unsafe-webgpu+angle-swiftshader', channel: 'chromium', args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] },
];

const probe = async () => {
  const out: Record<string, unknown> = {};
  const gpu = (navigator as any).gpu;
  out.hasNavigatorGpu = !!gpu;
  if (gpu) {
    try {
      const adapter = await gpu.requestAdapter();
      out.adapter = adapter ? { isFallback: adapter.isFallbackAdapter, info: { vendor: adapter.info?.vendor, architecture: adapter.info?.architecture, device: adapter.info?.device, description: adapter.info?.description } } : null;
      if (adapter) {
        try { await adapter.requestDevice(); out.device = true; } catch (e) { out.device = String(e); }
      }
    } catch (e) { out.adapterError = String(e); }
  }
  const c = document.createElement('canvas');
  const gl = c.getContext('webgl2') as WebGL2RenderingContext | null;
  out.webgl2 = !!gl;
  if (gl) {
    const ext = gl.getExtension('WEBGL_debug_renderer_info');
    out.glRenderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
  }
  return out;
};

for (const c of candidates) {
  const browser = await chromium.launch({ channel: c.channel, args: c.args, env: { ...process.env, ...c.env } as Record<string, string> });
  try {
    const page = await browser.newPage();
    // WebGPU needs a secure context; a routed http://localhost origin is one, about:blank is not.
    await page.route('http://localhost/probe', (r) => r.fulfill({ contentType: 'text/html', body: '<html></html>' }));
    await page.goto('http://localhost/probe');
    console.log(c.name, JSON.stringify(await page.evaluate(probe)));
  } catch (e) {
    console.log(c.name, 'ERROR', String(e).split('\n')[0]);
  } finally {
    await browser.close();
  }
}
