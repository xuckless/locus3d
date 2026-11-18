// Worker: shims the few DOM globals odin.js/wgpu.js touch, then runs the wasm. All WebGPU calls happen here.

// odin.js and wgpu.js end with `window.odin = ...` and call `window.requestAnimationFrame`; a dedicated
// worker has both on its global scope, so aliasing `window` is enough.
globalThis.window = globalThis;
importScripts("vendor/odin.js", "vendor/wgpu.js");

onmessage = async (e) => {
	const canvas = e.data.canvas;
	// wgpuInstanceCreateSurface does `document.querySelector(sel)` and `instanceof HTMLCanvasElement`.
	// Serve the transferred OffscreenCanvas through those two names.
	globalThis.document = { querySelector: (sel) => (sel === "#canvas" ? canvas : null), getElementById: () => undefined, hidden: false };
	globalThis.HTMLCanvasElement = OffscreenCanvas;
	try {
		const mem = new odin.WasmMemoryInterface();
		const gpu = new odin.WebGPUInterface(mem);
		await odin.runWasm("triangle.wasm", null, { wgpu: gpu.getInterface() }, mem);
		postMessage("started");
	} catch (err) {
		postMessage("error: " + err.message);
		throw err;
	}
};
