// The render targets of a frame: where the scene is drawn (canvas, or three/webgpu's linear RGBA16F frame buffer
// target), optional MSAA color, the depth(-stencil) buffer, and the attachments a scene pass uses.
package render

import "../abi"
import "../rhi"

// What the targets must look like this frame; a change re-creates them.
Target_Desc :: struct {
	width:        u32,
	height:       u32,
	samples:      u32,
	linear:       bool, // scene into a linear framebuffer + output pass
	depth_format: rhi.Texture_Format, // None: no depth buffer
}

Targets :: struct {
	desc:        Target_Desc,
	msaa:        rhi.Texture, // samples > 1: multisampled color, resolved at the end of the scene pass
	framebuffer: rhi.Texture, // linear: single-sample RGBA16F read by the output pass
	depth:       rhi.Texture,
	output:      rhi.Bind_Group, // the framebuffer, for the output pass
}

target_desc :: proc "contextless" (f: ^abi.Frame_Record, rules: ^Facade_Rules) -> Target_Desc {
	depth := rhi.Texture_Format.None
	if f.flags & u32(abi.Frame_Flag.Depth_Buffer) != 0 {
		stencil := f.flags & u32(abi.Frame_Flag.Stencil_Buffer) != 0
		reversed := f.flags & u32(abi.Frame_Flag.Reversed_Depth) != 0
		depth = .Depth24_Plus_Stencil8 if stencil else .Depth32_Float if reversed else .Depth24_Plus
	}
	return {
		width        = f.width,
		height       = f.height,
		samples      = 4 if f.samples > 1 else 1,
		linear       = rules.linear_framebuffer && f.output == .SRGB,
		depth_format = depth,
	}
}

// Format the scene pass renders into.
scene_format :: proc "contextless" (t: ^Targets) -> rhi.Texture_Format {
	return .RGBA16_Float if t.desc.linear else .Surface
}

ensure_targets :: proc "contextless" (t: ^Targets, d: ^rhi.Device, l: ^Layouts, desc: Target_Desc) {
	if desc == t.desc && (t.depth.texture != nil || desc.depth_format == .None) do return
	release_targets(t)
	t.desc = desc
	if desc.width == 0 || desc.height == 0 do return
	format := rhi.Texture_Format.RGBA16_Float if desc.linear else .Surface
	if desc.samples > 1 do t.msaa = rhi.create_texture(d, format, desc.width, desc.height, desc.samples, false)
	if desc.linear {
		t.framebuffer = rhi.create_texture(d, .RGBA16_Float, desc.width, desc.height, 1, true)
		resources := [1]rhi.Bind_Resource{{binding = 0, view = t.framebuffer.view}}
		t.output = rhi.create_bind_group(d, l.texture, resources[:])
	}
	if desc.depth_format != .None do t.depth = rhi.create_texture(d, desc.depth_format, desc.width, desc.height, desc.samples, false)
}

release_targets :: proc "contextless" (t: ^Targets) {
	rhi.release_texture(&t.msaa)
	rhi.release_texture(&t.framebuffer)
	rhi.release_texture(&t.depth)
	rhi.release_bind_group(t.output)
	t^ = {}
}

// Color, resolve and depth attachments of the scene pass drawing into `surface`.
scene_attachments :: proc "contextless" (t: ^Targets, surface: rhi.View) -> (color: rhi.View, resolve: rhi.View, depth: rhi.View) {
	final := t.framebuffer.view if t.desc.linear else surface
	if t.desc.samples > 1 do return t.msaa.view, final, t.depth.view
	return final, nil, t.depth.view
}
