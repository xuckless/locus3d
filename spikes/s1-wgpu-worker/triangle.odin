// S1 spike: draws one solid triangle with vendor:wgpu to a canvas selected by "#canvas", driven by the JS-side `step` loop.
package s1

import "base:runtime"
import "vendor:wgpu"

CANVAS_SELECTOR :: "#canvas"
CLEAR_COLOR :: wgpu.Color{0.1, 0.2, 0.4, 1}

// Fragment color (1, 0.5, 0) = 255,128,0 in the canvas; the check asserts this at the center.
SHADER :: `
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
	var p = array<vec2f, 3>(vec2f(0.0, 0.8), vec2f(-0.8, -0.8), vec2f(0.8, -0.8));
	return vec4f(p[i], 0.0, 1.0);
}
@fragment fn fs() -> @location(0) vec4f { return vec4f(1.0, 0.5, 0.0, 1.0); }
`

// The async adapter/device requests complete from JS promise callbacks, so the whole setup is one explicit state.
Phase :: enum {
	Requesting_Adapter,
	Requesting_Device,
	Ready,
	Failed,
}

App :: struct {
	phase:    Phase,
	instance: wgpu.Instance,
	surface:  wgpu.Surface,
	adapter:  wgpu.Adapter,
	device:   wgpu.Device,
	queue:    wgpu.Queue,
	pipeline: wgpu.RenderPipeline,
}

app: App

main :: proc() {
	app.instance = wgpu.CreateInstance(nil)
	if app.instance == nil {
		app.phase = .Failed
		return
	}
	selector := wgpu.SurfaceSourceCanvasHTMLSelector{
		chain    = {sType = .SurfaceSourceCanvasHTMLSelector},
		selector = CANVAS_SELECTOR,
	}
	app.surface = wgpu.InstanceCreateSurface(app.instance, &{nextInChain = &selector})
	app.phase = .Requesting_Adapter
	wgpu.InstanceRequestAdapter(app.instance, nil, {callback = on_adapter, mode = .AllowSpontaneos})
}

on_adapter :: proc "c" (status: wgpu.RequestAdapterStatus, adapter: wgpu.Adapter, message: wgpu.StringView, u1, u2: rawptr) {
	context = runtime.default_context()
	if status != .Success || adapter == nil {
		app.phase = .Failed
		return
	}
	app.adapter = adapter
	app.phase = .Requesting_Device
	wgpu.AdapterRequestDevice(adapter, nil, {callback = on_device, mode = .AllowSpontaneos})
}

on_device :: proc "c" (status: wgpu.RequestDeviceStatus, device: wgpu.Device, message: wgpu.StringView, u1, u2: rawptr) {
	context = runtime.default_context()
	if status != .Success || device == nil {
		app.phase = .Failed
		return
	}
	app.device = device
	app.queue = wgpu.DeviceGetQueue(device)
	configure_surface_and_pipeline()
	app.phase = .Ready
}

// Surface size comes from the OffscreenCanvas dimensions on the JS side; wgpu.js reads them in Configure.
configure_surface_and_pipeline :: proc() {
	caps, _ := wgpu.SurfaceGetCapabilities(app.surface, app.adapter)
	format := caps.formats[0]
	wgpu.SurfaceConfigure(app.surface, &{
		device      = app.device,
		format      = format,
		usage       = {.RenderAttachment},
		width       = CANVAS_W,
		height      = CANVAS_H,
		alphaMode   = .Opaque,
		presentMode = .Fifo,
	})

	wgsl := wgpu.ShaderSourceWGSL{chain = {sType = .ShaderSourceWGSL}, code = SHADER}
	module := wgpu.DeviceCreateShaderModule(app.device, &{nextInChain = &wgsl})
	target := wgpu.ColorTargetState{format = format, writeMask = wgpu.ColorWriteMaskFlags_All}
	fragment := wgpu.FragmentState{module = module, entryPoint = "fs", targetCount = 1, targets = &target}
	app.pipeline = wgpu.DeviceCreateRenderPipeline(app.device, &{
		vertex    = {module = module, entryPoint = "vs"},
		primitive = {topology = .TriangleList, cullMode = .None},
		multisample = {count = 1, mask = 0xFFFFFFFF},
		fragment  = &fragment,
	})
}

CANVAS_W :: 256
CANVAS_H :: 256

// Exported for odin.js `runWasm`'s frame loop; returns false to stop.
@(export)
step :: proc(dt: f64) -> bool {
	switch app.phase {
	case .Requesting_Adapter, .Requesting_Device:
		return true
	case .Failed:
		return false
	case .Ready:
		draw()
		return true
	}
	return false
}

draw :: proc() {
	st := wgpu.SurfaceGetCurrentTexture(app.surface)
	view := wgpu.TextureCreateView(st.texture)
	encoder := wgpu.DeviceCreateCommandEncoder(app.device, nil)
	attachment := wgpu.RenderPassColorAttachment{
		view       = view,
		depthSlice = wgpu.DEPTH_SLICE_UNDEFINED,
		loadOp     = .Clear,
		storeOp    = .Store,
		clearValue = CLEAR_COLOR,
	}
	pass := wgpu.CommandEncoderBeginRenderPass(encoder, &{colorAttachmentCount = 1, colorAttachments = &attachment})
	wgpu.RenderPassEncoderSetPipeline(pass, app.pipeline)
	wgpu.RenderPassEncoderDraw(pass, 3, 1, 0, 0)
	wgpu.RenderPassEncoderEnd(pass)
	cmd := wgpu.CommandEncoderFinish(encoder)
	wgpu.QueueSubmit(app.queue, {cmd})
	wgpu.CommandBufferRelease(cmd)
	wgpu.RenderPassEncoderRelease(pass)
	wgpu.CommandEncoderRelease(encoder)
	wgpu.TextureViewRelease(view)
	wgpu.TextureRelease(st.texture)
}
