// ShaderLib.basic (MeshBasicMaterial) in WGSL, without maps, light map, AO map and env map (later steps).
// Translated from three.js r187 src/renderers/shaders/ShaderLib/meshbasic.glsl.js and the chunks it includes.
package shaderlib

MESHBASIC_WGSL :: COMMON_OVERRIDES + BINDINGS + COLORSPACE_PARS_FRAGMENT + FOG_FRAGMENT + ALPHATEST_FRAGMENT + OUTPUT_FRAGMENT + `
struct VertexIn {
	@builtin(instance_index) instance: u32,
	@location(0) position: vec3f,
	@location(3) color: vec4f,
};
struct Varyings {
	@builtin(position) position: vec4f,
	@location(0) color: vec4f,
	@location(1) fog_depth: f32,
};

@vertex fn vs(in: VertexIn) -> Varyings {
	var out: Varyings;
	// color_vertex: vColor = vec3/vec4(1) *= color
	out.color = vec4f(1.0);
	if (VERTEX_COLOR_CHANNELS == 3u) { out.color = vec4f(in.color.rgb, 1.0); }
	if (VERTEX_COLOR_CHANNELS == 4u) { out.color = in.color; }
	// project_vertex, fog_vertex
	let mv_position = objects[in.instance].model_view * vec4f(in.position, 1.0);
	out.position = frame.projection * mv_position;
	out.fog_depth = -mv_position.z;
	return out;
}

@fragment fn fs(v: Varyings) -> @location(0) vec4f {
	var diffuse_color = vec4f(material.diffuse.rgb, material.diffuse.a);
	// color_fragment
	if (VERTEX_COLOR_CHANNELS == 3u) { diffuse_color = vec4f(diffuse_color.rgb * v.color.rgb, diffuse_color.a); }
	if (VERTEX_COLOR_CHANNELS == 4u) { diffuse_color *= v.color; }
	diffuse_color.a = alphatest_fragment(diffuse_color.a);
	// no light map: indirectDiffuse = vec3(1) * diffuseColor.rgb
	return output_fragment(diffuse_color.rgb, diffuse_color.a, v.fog_depth);
}
`
