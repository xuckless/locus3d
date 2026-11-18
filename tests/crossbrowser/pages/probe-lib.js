// Helpers shared by the probe's main thread and worker: each probe returns {present|ok, ...detail} and settle() turns throws into {error}.

/** Runs one probe; a throw or rejection becomes {error} so one failure never hides the others. */
export const settle = async (fn) => {
  try { return await fn(); } catch (e) { return { error: `${e && e.name}: ${e && e.message}` }; }
};

export const probeGpu = async () => {
  if (typeof navigator === 'undefined' || !navigator.gpu) return { present: false };
  const adapter = await navigator.gpu.requestAdapter();
  if (!adapter) return { present: true, adapter: null };
  const info = adapter.info ?? (adapter.requestAdapterInfo ? await adapter.requestAdapterInfo() : {});
  const out = {
    present: true,
    adapter: { vendor: info.vendor, architecture: info.architecture, device: info.device, description: info.description, isFallbackAdapter: adapter.isFallbackAdapter, features: [...adapter.features].length },
    preferredCanvasFormat: navigator.gpu.getPreferredCanvasFormat(),
  };
  const device = await adapter.requestDevice();
  out.device = { ok: true, maxTextureDimension2D: device.limits.maxTextureDimension2D };
  device.destroy();
  return out;
};

export const probeWebGpuContext = async (canvas) => {
  const ctx = canvas.getContext('webgpu');
  if (!ctx) return { ok: false, reason: 'getContext("webgpu") returned null' };
  const adapter = await navigator.gpu.requestAdapter();
  const device = await adapter.requestDevice();
  ctx.configure({ device, format: navigator.gpu.getPreferredCanvasFormat() });
  const tex = ctx.getCurrentTexture();
  device.destroy();
  return { ok: true, textureWidth: tex.width };
};

export const probeWebGl2 = (canvas) => {
  const gl = canvas.getContext('webgl2');
  if (!gl) return { ok: false, reason: 'getContext("webgl2") returned null' };
  return { ok: true, version: gl.getParameter(gl.VERSION) };
};
