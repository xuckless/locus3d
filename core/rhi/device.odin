// RHI device lifecycle on WebGPU (vendor:wgpu): adapter/device acquisition as one explicit phase, surface configuration, errors.
// Nothing above core/rhi calls a GPU API; the renderer talks to these procs and types only.
package rhi

import "base:runtime"
import "vendor:wgpu"

// Device acquisition is asynchronous (promise callbacks on web), so its progress is one explicit state.
//   Idle -> Requesting_Adapter -> Requesting_Device -> Ready, and any of the requesting phases -> Failed.
Phase :: enum u32 {
	Idle               = 0,
	Requesting_Adapter = 1,
	Requesting_Device  = 2,
	Ready              = 3,
	Failed             = 4,
}

// Host callbacks supplied by the platform layer; the RHI reports through them and never imports platform code.
Host :: struct {
	phase_changed: proc "contextless" (phase: Phase),
	error:         proc "contextless" (message: string),
}

Device :: struct {
	phase:    Phase,
	host:     Host,
	ctx:      runtime.Context, // used only inside wgpu callbacks (worker / single instance; never the query instance)
	instance: wgpu.Instance,
	surface:  wgpu.Surface,
	adapter:  wgpu.Adapter,
	device:   wgpu.Device,
	queue:    wgpu.Queue,
	format:   wgpu.TextureFormat,
	surface_width:  u32, // currently configured size; 0 = not configured
	surface_height: u32,
	surface_alpha:  Alpha_Mode,
}

// How the canvas composites the drawing buffer's alpha.
Alpha_Mode :: enum u32 {
	Opaque,
	Premultiplied,
}

ALPHA_MODE :: [Alpha_Mode]wgpu.CompositeAlphaMode {
	.Opaque        = .Opaque,
	.Premultiplied = .Premultiplied,
}

// Starts acquiring an adapter and device for the canvas the host resolves `canvas_selector` to.
start :: proc(d: ^Device, canvas_selector: string, host: Host) {
	d.host = host
	d.ctx = context
	d.instance = wgpu.CreateInstance(nil)
	if d.instance == nil {
		fail(d, "WebGPU is not available (CreateInstance returned nil)")
		return
	}
	selector := wgpu.SurfaceSourceCanvasHTMLSelector{chain = {sType = .SurfaceSourceCanvasHTMLSelector}, selector = canvas_selector}
	d.surface = wgpu.InstanceCreateSurface(d.instance, &{nextInChain = &selector})
	set_phase(d, .Requesting_Adapter)
	wgpu.InstanceRequestAdapter(d.instance, nil, {callback = on_adapter, mode = .AllowSpontaneos, userdata1 = d})
}

// (Re)configures the surface when the requested drawing-buffer size or alpha mode differs from the configured one.
ensure_surface :: proc "contextless" (d: ^Device, width, height: u32, alpha: Alpha_Mode) {
	if d.phase != .Ready || width == 0 || height == 0 do return
	if width == d.surface_width && height == d.surface_height && alpha == d.surface_alpha do return
	modes := ALPHA_MODE
	wgpu.SurfaceConfigure(d.surface, &{
		device      = d.device,
		format      = d.format,
		usage       = {.RenderAttachment},
		width       = width,
		height      = height,
		alphaMode   = modes[alpha],
		presentMode = .Fifo,
	})
	d.surface_width, d.surface_height, d.surface_alpha = width, height, alpha
}

@(private)
set_phase :: proc "contextless" (d: ^Device, phase: Phase) {
	d.phase = phase
	if d.host.phase_changed != nil do d.host.phase_changed(phase)
}

@(private)
fail :: proc "contextless" (d: ^Device, message: string) {
	if d.host.error != nil do d.host.error(message)
	set_phase(d, .Failed)
}

@(private)
on_adapter :: proc "c" (status: wgpu.RequestAdapterStatus, adapter: wgpu.Adapter, message: wgpu.StringView, userdata1, userdata2: rawptr) {
	d := (^Device)(userdata1)
	context = d.ctx
	if status != .Success || adapter == nil {
		fail(d, message if len(message) > 0 else "requestAdapter failed")
		return
	}
	d.adapter = adapter
	set_phase(d, .Requesting_Device)
	wgpu.AdapterRequestDevice(adapter, &{
		uncapturedErrorCallbackInfo = {callback = on_uncaptured_error, userdata1 = d},
		deviceLostCallbackInfo = {callback = on_device_lost, mode = .AllowSpontaneos, userdata1 = d},
	}, {callback = on_device, mode = .AllowSpontaneos, userdata1 = d})
}

@(private)
on_device :: proc "c" (status: wgpu.RequestDeviceStatus, device: wgpu.Device, message: wgpu.StringView, userdata1, userdata2: rawptr) {
	d := (^Device)(userdata1)
	context = d.ctx
	if status != .Success || device == nil {
		fail(d, message if len(message) > 0 else "requestDevice failed")
		return
	}
	d.device = device
	d.queue = wgpu.DeviceGetQueue(device)
	format, ok := pick_format(d)
	if !ok {
		fail(d, "surface offers no non-sRGB 8-bit format")
		return
	}
	d.format = format
	set_phase(d, .Ready)
}

// Shaders and the output pass write encoded values themselves, so the surface must not apply an sRGB transfer.
@(private)
pick_format :: proc(d: ^Device) -> (wgpu.TextureFormat, bool) {
	caps, status := wgpu.SurfaceGetCapabilities(d.surface, d.adapter)
	if status != .Success do return .Undefined, false
	defer wgpu.SurfaceCapabilitiesFreeMembers(caps)
	for f in caps.formats[:caps.formatCount] {
		if f == .BGRA8Unorm || f == .RGBA8Unorm do return f, true
	}
	return .Undefined, false
}

@(private)
on_uncaptured_error :: proc "c" (device: ^wgpu.Device, type: wgpu.ErrorType, message: wgpu.StringView, userdata1, userdata2: rawptr) {
	d := (^Device)(userdata1)
	if d.host.error != nil do d.host.error(message if len(message) > 0 else "uncaptured WebGPU error")
}

@(private)
on_device_lost :: proc "c" (device: ^wgpu.Device, reason: wgpu.DeviceLostReason, message: wgpu.StringView, userdata1, userdata2: rawptr) {
	d := (^Device)(userdata1)
	if reason == .Destroyed do return
	fail(d, message if len(message) > 0 else "WebGPU device lost")
}
