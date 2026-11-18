// GENERATED FILE, DO NOT EDIT. Source: tools/layout/schema.ts. Regenerate with `pnpm layout`.
package abi

// Slots per pool chunk (a power of two); global slot g lives in chunk g / CHUNK_SLOTS.
CHUNK_SLOTS :: 4096
// u32 words of one group dirty bitmap.
CHUNK_WORDS :: 128
// Chunks a pool may grow to (256 object chunks = 1M objects).
MAX_POOL_CHUNKS :: 256
// Members of Pool_Kind.
POOL_KIND_COUNT :: 11
// Matrix entries per matrix-list chunk.
MATRIX_LIST_CHUNK :: 1024
// World-matrix update roots one commit buffer can carry (merged commits accumulate them).
MAX_UPDATE_ROOTS :: 4
// Bytes per staging chunk; one upload piece never spans two chunks (js/src/runtime/uploads.ts).
STAGING_CHUNK_BYTES :: 1048576
// Upload entries per upload-list chunk.
UPLOAD_LIST_CHUNK :: 1024
// Entries of the engine-to-main geometry request ring.
GEOMETRY_REQUEST_CAPACITY :: 256
// Commit buffers in the frame channel (js/src/runtime/frame-protocol.ts).
COMMIT_BUFFER_COUNT :: 2
// Bytes of the main-thread query instance stack.
QUERY_STACK_SIZE :: 262144
// Bytes reserved for the query instance TLS block.
QUERY_TLS_CAPACITY :: 4096
// Members of Vertex_Attribute (vertex views per geometry record).
VERTEX_ATTRIBUTE_COUNT :: 4

// Scalar of facade-visible transforms (S9): f64 so reads match Three.js doubles; the renderer derives f32 GPU data camera-relative.
Real :: f64

// What an object slot represents; selects how the renderer treats it.
Object_Kind :: enum u32 {
	// Free slot.
	None = 0,
	// Plain Object3D / Group.
	Object = 1,
	Scene = 2,
	Mesh = 3,
	Camera = 4,
}

// Bits of Object_Node.flags.
Node_Flag :: enum u32 {
	// Object3D.visible.
	Visible = 1,
	// Object3D.matrixAutoUpdate: the node forces world recomputation of its subtree.
	Auto = 2,
	// Object3D.matrixWorldAutoUpdate: a forced node recomputes its world matrix.
	World_Auto = 4,
	// The local matrix comes from main (matrix list) instead of composing position/quaternion/scale (manual matrix or pivot).
	Local_From_Main = 8,
	// Mesh with a material array: `material` is a List handle (one entry per array element) and every geometry group draws with its element.
	Material_Array = 16,
	// Object3D.frustumCulled.
	Frustum_Culled = 32,
	// Group (isGroup): its renderOrder becomes the groupOrder of its subtree when it passes the layers test.
	Group = 64,
}

// Index into Pools.tables.
Pool_Kind :: enum u32 {
	Object = 0,
	Material = 1,
	Geometry = 2,
	// Matrix list chunks of commit buffer 0.
	Matrix_List_0 = 3,
	// Matrix list chunks of commit buffer 1.
	Matrix_List_1 = 4,
	Attribute = 5,
	// Staging chunks (upload bytes) of commit buffer 0.
	Staging_0 = 6,
	// Staging chunks of commit buffer 1.
	Staging_1 = 7,
	// Upload-list chunks of commit buffer 0.
	Upload_List_0 = 8,
	// Upload-list chunks of commit buffer 1.
	Upload_List_1 = 9,
	List = 10,
}

// GPU vertex format of an attribute view (array type x itemSize); None = the engine cannot draw it yet.
Vertex_Format :: enum u32 {
	None = 0,
	Float32x2 = 1,
	Float32x3 = 2,
	Float32x4 = 3,
	Float32 = 4,
	Unorm8x2 = 5,
	Unorm8x4 = 6,
	Snorm8x2 = 7,
	Snorm8x4 = 8,
	Unorm16x2 = 9,
	Unorm16x4 = 10,
	Snorm16x2 = 11,
	Snorm16x4 = 12,
}

// GPU index format of an index attribute; None = not indexed (or a format the engine cannot draw).
Index_Format :: enum u32 {
	None = 0,
	Uint16 = 1,
	Uint32 = 2,
}

// Vertex inputs a geometry record names (index into Geometry_Record.attributes); the built-in shaders use these locations.
Vertex_Attribute :: enum u32 {
	Position = 0,
	Normal = 1,
	Uv = 2,
	Color = 3,
}

// Which built-in shader a material record selects (core/render/shaderlib).
Material_Kind :: enum u32 {
	// A material class the engine cannot draw yet: skipped.
	Unsupported = 0,
	// MeshBasicMaterial.
	Basic = 1,
}

// Bits of Material_Record.flags. Variant_* bits are latched by main at material.version changes (three compiles them into the program); the others are read every frame.
Material_Flag :: enum u32 {
	Transparent = 1,
	Depth_Test = 2,
	Depth_Write = 4,
	Color_Write = 8,
	Visible = 16,
	Alpha_To_Coverage = 32,
	// Blend-state part of material.premultipliedAlpha.
	Premultiplied_Alpha = 64,
	Polygon_Offset = 128,
	Stencil_Write = 256,
	Force_Single_Pass = 512,
	Allow_Override = 1024,
	// material.vertexColors.
	Variant_Vertex_Colors = 2048,
	// material.fog.
	Variant_Fog = 4096,
	// material.alphaTest > 0 (USE_ALPHATEST).
	Variant_Alpha_Test = 8192,
	// transparent false, NormalBlending, no alphaToCoverage (OPAQUE: alpha written as 1).
	Variant_Opaque = 16384,
	// PREMULTIPLIED_ALPHA: the shader multiplies rgb by alpha.
	Variant_Premultiplied_Alpha = 32768,
	// ALPHA_TO_COVERAGE: the alpha test becomes a smoothstep.
	Variant_Alpha_To_Coverage = 65536,
}

// three's side constants.
Side :: enum u32 {
	Front = 0,
	Back = 1,
	Double = 2,
}

// three's blending constants.
Blending :: enum u32 {
	No = 0,
	Normal = 1,
	Additive = 2,
	Subtractive = 3,
	Multiply = 4,
	Custom = 5,
}

// three's blend equation constants.
Blend_Equation :: enum u32 {
	Add = 100,
	Subtract = 101,
	Reverse_Subtract = 102,
	Min = 103,
	Max = 104,
}

// three's blend factor constants.
Blend_Factor :: enum u32 {
	Zero = 200,
	One = 201,
	Src_Color = 202,
	One_Minus_Src_Color = 203,
	Src_Alpha = 204,
	One_Minus_Src_Alpha = 205,
	Dst_Alpha = 206,
	One_Minus_Dst_Alpha = 207,
	Dst_Color = 208,
	One_Minus_Dst_Color = 209,
	Src_Alpha_Saturate = 210,
	Constant_Color = 211,
	One_Minus_Constant_Color = 212,
	Constant_Alpha = 213,
	One_Minus_Constant_Alpha = 214,
}

// three's depth function constants.
Depth_Func :: enum u32 {
	Never = 0,
	Always = 1,
	Less = 2,
	Less_Equal = 3,
	Equal = 4,
	Greater_Equal = 5,
	Greater = 6,
	Not_Equal = 7,
}

// three's stencil function constants.
Stencil_Func :: enum u32 {
	Never = 512,
	Less = 513,
	Equal = 514,
	Less_Equal = 515,
	Greater = 516,
	Not_Equal = 517,
	Greater_Equal = 518,
	Always = 519,
}

// three's stencil operation constants.
Stencil_Op :: enum u32 {
	Zero = 0,
	Invert = 5386,
	Keep = 7680,
	Replace = 7681,
	Increment = 7682,
	Decrement = 7683,
	Increment_Wrap = 34055,
	Decrement_Wrap = 34056,
}

// scene.fog: none, Fog (linear) or FogExp2.
Fog_Kind :: enum u32 {
	None = 0,
	Linear = 1,
	Exp2 = 2,
}

// three's coordinate system constants: the clip-space depth range camera.projectionMatrix was built for.
Coordinate_System :: enum u32 {
	// z in [-w, w].
	WebGL = 2000,
	// z in [0, w].
	WebGPU = 2001,
}

// Which three renderer the facade reproduces; selects color pipeline, depth-test and sort rules (core/render/facade.odin).
Facade :: enum u32 {
	// WebGLRenderer.
	WebGL = 0,
	// WebGPURenderer (three/webgpu).
	WebGPU = 1,
}

// renderer.outputColorSpace as a transfer function from the linear working space.
Output_Transfer :: enum u32 {
	Linear = 0,
	SRGB = 1,
}

// Canvas compositing of the drawing buffer.
Alpha_Mode :: enum u32 {
	Opaque = 0,
	Premultiplied = 1,
}

// Bits of Frame_Record.flags.
Frame_Flag :: enum u32 {
	// camera.reversedDepth: depth cleared to 0, depth functions flipped.
	Reversed_Depth = 1,
	// renderer.sortObjects.
	Sort_Objects = 2,
	Scissor_Test = 4,
	// Clear color before drawing (autoClear/autoClearColor, a Color background, or clear()).
	Clear_Color = 8,
	Clear_Depth = 16,
	Clear_Stencil = 32,
	// The drawing buffer has depth (constructor `depth`).
	Depth_Buffer = 64,
	// The drawing buffer has stencil (constructor `stencil`).
	Stencil_Buffer = 128,
}

// What an upload entry asks of the GPU buffer of an attribute slot.
Upload_Op :: enum u32 {
	// Unused entry.
	None = 0,
	// Copy staged bytes into the buffer, (re)creating it at buffer_size for a new generation or size.
	Write = 1,
	// Free the buffer of this generation (dispose, collection, or a replaced attribute).
	Release = 2,
}

// Which matrix state a matrix entry carries.
Matrix_Role :: enum u32 {
	// Object3D.matrix.
	Local = 0,
	// Object3D.matrixWorld.
	World = 1,
}

// Commit buffer ownership states (frame-protocol.ts owns the transition table). Free is the .bss default.
Commit_State :: enum u32 {
	// Owned by main, empty.
	Free = 0,
	// Owned by main, being filled.
	Writing = 1,
	// Published; whoever wins the CAS owns it.
	Ready = 2,
	// Owned by the engine, being applied.
	Reading = 3,
}

// GPU device acquisition phase reported through locus_host.gpu_phase_changed.
Gpu_Phase :: enum u32 {
	Idle = 0,
	Requesting_Adapter = 1,
	Requesting_Device = 2,
	Ready = 3,
	Failed = 4,
}

// Which copy a test probe reads.
Probe_Source :: enum u32 {
	// The render copy (what the frame protocol delivered).
	Render = 0,
	// Main's live copy, read with no protocol: the negative control.
	Live = 1,
}

// Per-frame renderer inputs written by renderer.render(): scene, camera, targets, clear, fog and output state.
Frame_Record :: struct {
	// Object handle (global slot + 1) of the scene; 0 = none.
	scene: u32,
	// Generation the scene slot must have.
	scene_generation: u32,
	// Object handle of the camera; 0 = none.
	camera: u32,
	// Generation the camera slot must have.
	camera_generation: u32,
	// Drawing-buffer width in device pixels.
	width: u32,
	// Drawing-buffer height in device pixels.
	height: u32,
	// Renderer class the facade reproduces.
	facade: Facade,
	// renderer.outputColorSpace.
	output: Output_Transfer,
	// Canvas alpha mode (constructor alpha / premultipliedAlpha).
	alpha_mode: Alpha_Mode,
	// camera.coordinateSystem (depth range of `projection`).
	coordinate_system: Coordinate_System,
	// Frame_Flag bits.
	flags: u32,
	// MSAA sample count (1 or 4).
	samples: u32,
	// camera.layers.mask.
	camera_layers: u32,
	// Material handle of scene.overrideMaterial; 0 = none.
	override_material: u32,
	// scene.fog kind.
	fog: Fog_Kind,
	// renderer.getClearStencil().
	clear_stencil: u32,
	// rgba as the target stores it (encoded for the target, premultiplied where three premultiplies).
	clear_color: [4]f32,
	// x, y (from the top-left), width, height in device pixels.
	viewport: [4]f32,
	// x, y (from the top-left), width, height in device pixels.
	scissor: [4]f32,
	// Fog color in the space the shader mixes in (rgb; a unused).
	fog_color: [4]f32,
	// near, far, density, 0.
	fog_params: [4]f32,
	// Depth clear value (already flipped for a reversed depth buffer).
	clear_depth: f32,
	// Unused.
	pad: u32,
	// camera.projectionMatrix (column-major).
	projection: [16]Real,
	// camera.matrixWorldInverse (column-major).
	view: [16]Real,
}

Frame_Record_SIZE :: 408
Frame_Record_ALIGN :: 8
Frame_Record_STRIDE :: 408

#assert(size_of(Frame_Record) == Frame_Record_SIZE)
#assert(align_of(Frame_Record) == Frame_Record_ALIGN)
#assert(offset_of(Frame_Record, scene) == 0)
#assert(offset_of(Frame_Record, scene_generation) == 4)
#assert(offset_of(Frame_Record, camera) == 8)
#assert(offset_of(Frame_Record, camera_generation) == 12)
#assert(offset_of(Frame_Record, width) == 16)
#assert(offset_of(Frame_Record, height) == 20)
#assert(offset_of(Frame_Record, facade) == 24)
#assert(offset_of(Frame_Record, output) == 28)
#assert(offset_of(Frame_Record, alpha_mode) == 32)
#assert(offset_of(Frame_Record, coordinate_system) == 36)
#assert(offset_of(Frame_Record, flags) == 40)
#assert(offset_of(Frame_Record, samples) == 44)
#assert(offset_of(Frame_Record, camera_layers) == 48)
#assert(offset_of(Frame_Record, override_material) == 52)
#assert(offset_of(Frame_Record, fog) == 56)
#assert(offset_of(Frame_Record, clear_stencil) == 60)
#assert(offset_of(Frame_Record, clear_color) == 64)
#assert(offset_of(Frame_Record, viewport) == 80)
#assert(offset_of(Frame_Record, scissor) == 96)
#assert(offset_of(Frame_Record, fog_color) == 112)
#assert(offset_of(Frame_Record, fog_params) == 128)
#assert(offset_of(Frame_Record, clear_depth) == 144)
#assert(offset_of(Frame_Record, pad) == 148)
#assert(offset_of(Frame_Record, projection) == 152)
#assert(offset_of(Frame_Record, view) == 280)

// Object3D.position.
Object_Position :: struct {
	// x, y, z.
	value: [3]Real,
}

Object_Position_SIZE :: 24
Object_Position_ALIGN :: 8
Object_Position_STRIDE :: 24

#assert(size_of(Object_Position) == Object_Position_SIZE)
#assert(align_of(Object_Position) == Object_Position_ALIGN)
#assert(offset_of(Object_Position, value) == 0)

// Object3D.quaternion.
Object_Quaternion :: struct {
	// x, y, z, w.
	value: [4]Real,
}

Object_Quaternion_SIZE :: 32
Object_Quaternion_ALIGN :: 8
Object_Quaternion_STRIDE :: 32

#assert(size_of(Object_Quaternion) == Object_Quaternion_SIZE)
#assert(align_of(Object_Quaternion) == Object_Quaternion_ALIGN)
#assert(offset_of(Object_Quaternion, value) == 0)

// Object3D.scale.
Object_Scale :: struct {
	// x, y, z.
	value: [3]Real,
}

Object_Scale_SIZE :: 24
Object_Scale_ALIGN :: 8
Object_Scale_STRIDE :: 24

#assert(size_of(Object_Scale) == Object_Scale_SIZE)
#assert(align_of(Object_Scale) == Object_Scale_ALIGN)
#assert(offset_of(Object_Scale, value) == 0)

// Object3D links and flags.
Object_Node :: struct {
	// What the slot represents; None for a free slot.
	kind: Object_Kind,
	// Bumped each time the slot is released; links name the generation they expect.
	generation: u32,
	// Parent object handle (global slot + 1); 0 = no parent.
	parent: u32,
	// Generation of the parent slot; a mismatch means the parent died (no parent).
	parent_generation: u32,
	// Node_Flag bits.
	flags: u32,
	// Geometry handle (Mesh only).
	geometry: u32,
	// Material handle, or List handle of the material array with Node_Flag.Material_Array (Mesh only).
	material: u32,
	// Object3D.id (the render-list sort tie-break).
	id: u32,
	// Object3D.layers.mask.
	layers: u32,
	// Object3D.renderOrder.
	render_order: f64,
}

Object_Node_SIZE :: 48
Object_Node_ALIGN :: 8
Object_Node_STRIDE :: 48

#assert(size_of(Object_Node) == Object_Node_SIZE)
#assert(align_of(Object_Node) == Object_Node_ALIGN)
#assert(offset_of(Object_Node, kind) == 0)
#assert(offset_of(Object_Node, generation) == 4)
#assert(offset_of(Object_Node, parent) == 8)
#assert(offset_of(Object_Node, parent_generation) == 12)
#assert(offset_of(Object_Node, flags) == 16)
#assert(offset_of(Object_Node, geometry) == 20)
#assert(offset_of(Object_Node, material) == 24)
#assert(offset_of(Object_Node, id) == 28)
#assert(offset_of(Object_Node, layers) == 32)
#assert(offset_of(Object_Node, render_order) == 40)

// Material state the render list and pipelines read (js/src/renderers/material-binding.ts writes it).
Material_Record :: struct {
	// Bumped each time main rewrites the record (the engine re-uploads its uniforms).
	revision: u32,
	// Built-in shader.
	kind: Material_Kind,
	// Material_Flag bits.
	flags: u32,
	// material.side.
	side: Side,
	// material.blending.
	blending: Blending,
	// material.blendSrc.
	blend_src: Blend_Factor,
	// material.blendDst.
	blend_dst: Blend_Factor,
	// material.blendEquation.
	blend_equation: Blend_Equation,
	// material.blendSrcAlpha, or blendSrc when null.
	blend_src_alpha: Blend_Factor,
	// material.blendDstAlpha, or blendDst when null.
	blend_dst_alpha: Blend_Factor,
	// material.blendEquationAlpha, or blendEquation when null.
	blend_equation_alpha: Blend_Equation,
	// material.depthFunc.
	depth_func: Depth_Func,
	// material.stencilFunc.
	stencil_func: Stencil_Func,
	// material.stencilRef.
	stencil_ref: u32,
	// material.stencilFuncMask.
	stencil_func_mask: u32,
	// material.stencilWriteMask.
	stencil_write_mask: u32,
	// material.stencilFail.
	stencil_fail: Stencil_Op,
	// material.stencilZFail.
	stencil_zfail: Stencil_Op,
	// material.stencilZPass.
	stencil_zpass: Stencil_Op,
	// material.id (WebGL opaque sort key).
	id: u32,
	// Linear working-space diffuse rgb and opacity.
	color: [4]f32,
	// material.blendColor rgb and blendAlpha.
	blend_color: [4]f32,
	// material.alphaTest.
	alpha_test: f32,
	// material.polygonOffsetFactor.
	polygon_offset_factor: f32,
	// material.polygonOffsetUnits.
	polygon_offset_units: f32,
	// material.transmission (0 for classes without it): > 0 sorts into the transmissive list.
	transmission: f32,
}

Material_Record_SIZE :: 128
Material_Record_ALIGN :: 4
Material_Record_STRIDE :: 128

#assert(size_of(Material_Record) == Material_Record_SIZE)
#assert(align_of(Material_Record) == Material_Record_ALIGN)
#assert(offset_of(Material_Record, revision) == 0)
#assert(offset_of(Material_Record, kind) == 4)
#assert(offset_of(Material_Record, flags) == 8)
#assert(offset_of(Material_Record, side) == 12)
#assert(offset_of(Material_Record, blending) == 16)
#assert(offset_of(Material_Record, blend_src) == 20)
#assert(offset_of(Material_Record, blend_dst) == 24)
#assert(offset_of(Material_Record, blend_equation) == 28)
#assert(offset_of(Material_Record, blend_src_alpha) == 32)
#assert(offset_of(Material_Record, blend_dst_alpha) == 36)
#assert(offset_of(Material_Record, blend_equation_alpha) == 40)
#assert(offset_of(Material_Record, depth_func) == 44)
#assert(offset_of(Material_Record, stencil_func) == 48)
#assert(offset_of(Material_Record, stencil_ref) == 52)
#assert(offset_of(Material_Record, stencil_func_mask) == 56)
#assert(offset_of(Material_Record, stencil_write_mask) == 60)
#assert(offset_of(Material_Record, stencil_fail) == 64)
#assert(offset_of(Material_Record, stencil_zfail) == 68)
#assert(offset_of(Material_Record, stencil_zpass) == 72)
#assert(offset_of(Material_Record, id) == 76)
#assert(offset_of(Material_Record, color) == 80)
#assert(offset_of(Material_Record, blend_color) == 96)
#assert(offset_of(Material_Record, alpha_test) == 112)
#assert(offset_of(Material_Record, polygon_offset_factor) == 116)
#assert(offset_of(Material_Record, polygon_offset_units) == 120)
#assert(offset_of(Material_Record, transmission) == 124)

// Where one vertex attribute of a geometry sits in the GPU buffer of its data source.
Vertex_View :: struct {
	// Attribute handle (global slot + 1) of the data source; 0 = the geometry has no such attribute.
	attribute: u32,
	// Generation the attribute slot must have.
	generation: u32,
	// GPU format of one item (None: not drawable yet).
	format: Vertex_Format,
	// Byte offset of the first item (interleaved views).
	offset: u32,
	// Bytes between consecutive items.
	stride: u32,
	// attribute.itemSize (vertex colors: 3 = rgb, 4 = rgba).
	item_size: u32,
}

Vertex_View_SIZE :: 24
Vertex_View_ALIGN :: 4
Vertex_View_STRIDE :: 24

#assert(size_of(Vertex_View) == Vertex_View_SIZE)
#assert(align_of(Vertex_View) == Vertex_View_ALIGN)
#assert(offset_of(Vertex_View, attribute) == 0)
#assert(offset_of(Vertex_View, generation) == 4)
#assert(offset_of(Vertex_View, format) == 8)
#assert(offset_of(Vertex_View, offset) == 12)
#assert(offset_of(Vertex_View, stride) == 16)
#assert(offset_of(Vertex_View, item_size) == 20)

// What the renderer draws of a BufferGeometry: vertex views, index, groups, draw range and bounding sphere (core/geometry-binding.ts writes it). Attribute handles carry the generation they expect; a mismatch means the attribute was released.
Geometry_Record :: struct {
	// Bumped each time main rewrites the record; the engine requests a rewrite at most once per revision.
	revision: u32,
	// Attribute handle of the index; 0 = non-indexed.
	index: u32,
	// Generation the index attribute slot must have.
	index_generation: u32,
	// Index format (None with a nonzero index: not drawable yet).
	index_format: Index_Format,
	// groups.length.
	groups: u32,
	// List handle of groups[0] (entries: start, count, value = materialIndex); 0 = no groups.
	group_list: u32,
	// By Vertex_Attribute.
	attributes: [VERTEX_ATTRIBUTE_COUNT]Vertex_View,
	// drawRange.start.
	draw_start: f64,
	// drawRange.count (Infinity by default).
	draw_count: f64,
	// boundingSphere center x, y, z and radius (computed as three computes it on first culling).
	bounds: [4]f64,
}

Geometry_Record_SIZE :: 168
Geometry_Record_ALIGN :: 8
Geometry_Record_STRIDE :: 168

#assert(size_of(Geometry_Record) == Geometry_Record_SIZE)
#assert(align_of(Geometry_Record) == Geometry_Record_ALIGN)
#assert(offset_of(Geometry_Record, revision) == 0)
#assert(offset_of(Geometry_Record, index) == 4)
#assert(offset_of(Geometry_Record, index_generation) == 8)
#assert(offset_of(Geometry_Record, index_format) == 12)
#assert(offset_of(Geometry_Record, groups) == 16)
#assert(offset_of(Geometry_Record, group_list) == 20)
#assert(offset_of(Geometry_Record, attributes) == 24)
#assert(offset_of(Geometry_Record, draw_start) == 120)
#assert(offset_of(Geometry_Record, draw_count) == 128)
#assert(offset_of(Geometry_Record, bounds) == 136)

// One attribute data source (BufferAttribute or InterleavedBuffer) the engine keeps a GPU buffer for.
Attribute_Record :: struct {
	// Bumped each time the slot is released; geometry records name the generation they expect.
	generation: u32,
	// Unused.
	pad: u32,
	// The source's `count` (items; may be fractional, as in three).
	count: f64,
}

Attribute_Record_SIZE :: 16
Attribute_Record_ALIGN :: 8
Attribute_Record_STRIDE :: 16

#assert(size_of(Attribute_Record) == Attribute_Record_SIZE)
#assert(align_of(Attribute_Record) == Attribute_Record_ALIGN)
#assert(offset_of(Attribute_Record, generation) == 0)
#assert(offset_of(Attribute_Record, pad) == 4)
#assert(offset_of(Attribute_Record, count) == 8)

// One entry of a linked list (pool List): a geometry group, or one element of a mesh material array.
List_Entry :: struct {
	// Group start.
	start: f64,
	// Group count (may be Infinity).
	count: f64,
	// Group materialIndex, or a material handle (0 = undefined element).
	value: u32,
	// List handle of the next entry; 0 = last.
	next: u32,
}

List_Entry_SIZE :: 24
List_Entry_ALIGN :: 8
List_Entry_STRIDE :: 24

#assert(size_of(List_Entry) == List_Entry_SIZE)
#assert(align_of(List_Entry) == List_Entry_ALIGN)
#assert(offset_of(List_Entry, start) == 0)
#assert(offset_of(List_Entry, count) == 8)
#assert(offset_of(List_Entry, value) == 16)
#assert(offset_of(List_Entry, next) == 20)

// Dirty bitmap of one group of one chunk: bit s of word s / 32 = slot s.
Group_Bits :: struct {
	// Bits.
	words: [CHUNK_WORDS]u32,
}

Group_Bits_SIZE :: 512
Group_Bits_ALIGN :: 4
Group_Bits_STRIDE :: 512

#assert(size_of(Group_Bits) == Group_Bits_SIZE)
#assert(align_of(Group_Bits) == Group_Bits_ALIGN)
#assert(offset_of(Group_Bits, words) == 0)

// One copy of a Object chunk's records, group by group. Object3D state: local transform groups and the node (kind, links, flags).
Object_Groups :: struct {
	// Slot s at index s.
	position: [CHUNK_SLOTS]Object_Position,
	// Slot s at index s.
	quaternion: [CHUNK_SLOTS]Object_Quaternion,
	// Slot s at index s.
	scale: [CHUNK_SLOTS]Object_Scale,
	// Slot s at index s.
	node: [CHUNK_SLOTS]Object_Node,
}

Object_Groups_SIZE :: 524288
Object_Groups_ALIGN :: 8
Object_Groups_STRIDE :: 524288

#assert(size_of(Object_Groups) == Object_Groups_SIZE)
#assert(align_of(Object_Groups) == Object_Groups_ALIGN)
#assert(offset_of(Object_Groups, position) == 0)
#assert(offset_of(Object_Groups, quaternion) == 98304)
#assert(offset_of(Object_Groups, scale) == 229376)
#assert(offset_of(Object_Groups, node) == 327680)

// Per-group dirty bitmaps of a Object chunk for one commit buffer.
Object_Dirty :: struct {
	// Dirty slots of `position`.
	position: Group_Bits,
	// Dirty slots of `quaternion`.
	quaternion: Group_Bits,
	// Dirty slots of `scale`.
	scale: Group_Bits,
	// Dirty slots of `node`.
	node: Group_Bits,
}

Object_Dirty_SIZE :: 2048
Object_Dirty_ALIGN :: 4
Object_Dirty_STRIDE :: 2048

#assert(size_of(Object_Dirty) == Object_Dirty_SIZE)
#assert(align_of(Object_Dirty) == Object_Dirty_ALIGN)
#assert(offset_of(Object_Dirty, position) == 0)
#assert(offset_of(Object_Dirty, quaternion) == 512)
#assert(offset_of(Object_Dirty, scale) == 1024)
#assert(offset_of(Object_Dirty, node) == 1536)

// A chunk of Object slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets.
Object_Chunk :: struct #align (64) {
	// Main thread writes (facades, binding); read by commit and by the query instance.
	live: Object_Groups,
	// Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer).
	snap: [COMMIT_BUFFER_COUNT]Object_Groups,
	// Engine thread only: what the renderer draws.
	render: Object_Groups,
	// Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it.
	dirty: [COMMIT_BUFFER_COUNT]Object_Dirty,
}

Object_Chunk_SIZE :: 2101248
Object_Chunk_ALIGN :: 64
Object_Chunk_STRIDE :: 2101248

#assert(size_of(Object_Chunk) == Object_Chunk_SIZE)
#assert(align_of(Object_Chunk) == Object_Chunk_ALIGN)
#assert(offset_of(Object_Chunk, live) == 0)
#assert(offset_of(Object_Chunk, snap) == 524288)
#assert(offset_of(Object_Chunk, render) == 1572864)
#assert(offset_of(Object_Chunk, dirty) == 2097152)

// One copy of a Material chunk's records, group by group. Material state.
Material_Groups :: struct {
	// Slot s at index s.
	record: [CHUNK_SLOTS]Material_Record,
}

Material_Groups_SIZE :: 524288
Material_Groups_ALIGN :: 4
Material_Groups_STRIDE :: 524288

#assert(size_of(Material_Groups) == Material_Groups_SIZE)
#assert(align_of(Material_Groups) == Material_Groups_ALIGN)
#assert(offset_of(Material_Groups, record) == 0)

// Per-group dirty bitmaps of a Material chunk for one commit buffer.
Material_Dirty :: struct {
	// Dirty slots of `record`.
	record: Group_Bits,
}

Material_Dirty_SIZE :: 512
Material_Dirty_ALIGN :: 4
Material_Dirty_STRIDE :: 512

#assert(size_of(Material_Dirty) == Material_Dirty_SIZE)
#assert(align_of(Material_Dirty) == Material_Dirty_ALIGN)
#assert(offset_of(Material_Dirty, record) == 0)

// A chunk of Material slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets.
Material_Chunk :: struct #align (64) {
	// Main thread writes (facades, binding); read by commit and by the query instance.
	live: Material_Groups,
	// Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer).
	snap: [COMMIT_BUFFER_COUNT]Material_Groups,
	// Engine thread only: what the renderer draws.
	render: Material_Groups,
	// Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it.
	dirty: [COMMIT_BUFFER_COUNT]Material_Dirty,
}

Material_Chunk_SIZE :: 2098176
Material_Chunk_ALIGN :: 64
Material_Chunk_STRIDE :: 2098176

#assert(size_of(Material_Chunk) == Material_Chunk_SIZE)
#assert(align_of(Material_Chunk) == Material_Chunk_ALIGN)
#assert(offset_of(Material_Chunk, live) == 0)
#assert(offset_of(Material_Chunk, snap) == 524288)
#assert(offset_of(Material_Chunk, render) == 1572864)
#assert(offset_of(Material_Chunk, dirty) == 2097152)

// One copy of a Geometry chunk's records, group by group. Geometry state.
Geometry_Groups :: struct {
	// Slot s at index s.
	record: [CHUNK_SLOTS]Geometry_Record,
}

Geometry_Groups_SIZE :: 688128
Geometry_Groups_ALIGN :: 8
Geometry_Groups_STRIDE :: 688128

#assert(size_of(Geometry_Groups) == Geometry_Groups_SIZE)
#assert(align_of(Geometry_Groups) == Geometry_Groups_ALIGN)
#assert(offset_of(Geometry_Groups, record) == 0)

// Per-group dirty bitmaps of a Geometry chunk for one commit buffer.
Geometry_Dirty :: struct {
	// Dirty slots of `record`.
	record: Group_Bits,
}

Geometry_Dirty_SIZE :: 512
Geometry_Dirty_ALIGN :: 4
Geometry_Dirty_STRIDE :: 512

#assert(size_of(Geometry_Dirty) == Geometry_Dirty_SIZE)
#assert(align_of(Geometry_Dirty) == Geometry_Dirty_ALIGN)
#assert(offset_of(Geometry_Dirty, record) == 0)

// A chunk of Geometry slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets.
Geometry_Chunk :: struct #align (64) {
	// Main thread writes (facades, binding); read by commit and by the query instance.
	live: Geometry_Groups,
	// Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer).
	snap: [COMMIT_BUFFER_COUNT]Geometry_Groups,
	// Engine thread only: what the renderer draws.
	render: Geometry_Groups,
	// Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it.
	dirty: [COMMIT_BUFFER_COUNT]Geometry_Dirty,
}

Geometry_Chunk_SIZE :: 2753536
Geometry_Chunk_ALIGN :: 64
Geometry_Chunk_STRIDE :: 2753536

#assert(size_of(Geometry_Chunk) == Geometry_Chunk_SIZE)
#assert(align_of(Geometry_Chunk) == Geometry_Chunk_ALIGN)
#assert(offset_of(Geometry_Chunk, live) == 0)
#assert(offset_of(Geometry_Chunk, snap) == 688128)
#assert(offset_of(Geometry_Chunk, render) == 2064384)
#assert(offset_of(Geometry_Chunk, dirty) == 2752512)

// One copy of a Attribute chunk's records, group by group. GPU buffer state of one attribute data source (BufferAttribute or InterleavedBuffer).
Attribute_Groups :: struct {
	// Slot s at index s.
	record: [CHUNK_SLOTS]Attribute_Record,
}

Attribute_Groups_SIZE :: 65536
Attribute_Groups_ALIGN :: 8
Attribute_Groups_STRIDE :: 65536

#assert(size_of(Attribute_Groups) == Attribute_Groups_SIZE)
#assert(align_of(Attribute_Groups) == Attribute_Groups_ALIGN)
#assert(offset_of(Attribute_Groups, record) == 0)

// Per-group dirty bitmaps of a Attribute chunk for one commit buffer.
Attribute_Dirty :: struct {
	// Dirty slots of `record`.
	record: Group_Bits,
}

Attribute_Dirty_SIZE :: 512
Attribute_Dirty_ALIGN :: 4
Attribute_Dirty_STRIDE :: 512

#assert(size_of(Attribute_Dirty) == Attribute_Dirty_SIZE)
#assert(align_of(Attribute_Dirty) == Attribute_Dirty_ALIGN)
#assert(offset_of(Attribute_Dirty, record) == 0)

// A chunk of Attribute slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets.
Attribute_Chunk :: struct #align (64) {
	// Main thread writes (facades, binding); read by commit and by the query instance.
	live: Attribute_Groups,
	// Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer).
	snap: [COMMIT_BUFFER_COUNT]Attribute_Groups,
	// Engine thread only: what the renderer draws.
	render: Attribute_Groups,
	// Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it.
	dirty: [COMMIT_BUFFER_COUNT]Attribute_Dirty,
}

Attribute_Chunk_SIZE :: 263168
Attribute_Chunk_ALIGN :: 64
Attribute_Chunk_STRIDE :: 263168

#assert(size_of(Attribute_Chunk) == Attribute_Chunk_SIZE)
#assert(align_of(Attribute_Chunk) == Attribute_Chunk_ALIGN)
#assert(offset_of(Attribute_Chunk, live) == 0)
#assert(offset_of(Attribute_Chunk, snap) == 65536)
#assert(offset_of(Attribute_Chunk, render) == 196608)
#assert(offset_of(Attribute_Chunk, dirty) == 262144)

// One copy of a List chunk's records, group by group. Linked list entries: geometry groups and the material arrays of meshes.
List_Groups :: struct {
	// Slot s at index s.
	entry: [CHUNK_SLOTS]List_Entry,
}

List_Groups_SIZE :: 98304
List_Groups_ALIGN :: 8
List_Groups_STRIDE :: 98304

#assert(size_of(List_Groups) == List_Groups_SIZE)
#assert(align_of(List_Groups) == List_Groups_ALIGN)
#assert(offset_of(List_Groups, entry) == 0)

// Per-group dirty bitmaps of a List chunk for one commit buffer.
List_Dirty :: struct {
	// Dirty slots of `entry`.
	entry: Group_Bits,
}

List_Dirty_SIZE :: 512
List_Dirty_ALIGN :: 4
List_Dirty_STRIDE :: 512

#assert(size_of(List_Dirty) == List_Dirty_SIZE)
#assert(align_of(List_Dirty) == List_Dirty_ALIGN)
#assert(offset_of(List_Dirty, entry) == 0)

// A chunk of List slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets.
List_Chunk :: struct #align (64) {
	// Main thread writes (facades, binding); read by commit and by the query instance.
	live: List_Groups,
	// Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer).
	snap: [COMMIT_BUFFER_COUNT]List_Groups,
	// Engine thread only: what the renderer draws.
	render: List_Groups,
	// Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it.
	dirty: [COMMIT_BUFFER_COUNT]List_Dirty,
}

List_Chunk_SIZE :: 394240
List_Chunk_ALIGN :: 64
List_Chunk_STRIDE :: 394240

#assert(size_of(List_Chunk) == List_Chunk_SIZE)
#assert(align_of(List_Chunk) == List_Chunk_ALIGN)
#assert(offset_of(List_Chunk, live) == 0)
#assert(offset_of(List_Chunk, snap) == 98304)
#assert(offset_of(List_Chunk, render) == 294912)
#assert(offset_of(List_Chunk, dirty) == 393216)

// A matrix state main set outside a deferred world-matrix update (direct writes, explicit updates, manual matrices).
Matrix_Entry :: struct {
	// Global object slot.
	slot: u32,
	// Generation of the slot when written; stale entries are skipped.
	generation: u32,
	// Which matrix.
	role: Matrix_Role,
	// Unused.
	pad: u32,
	// Column-major elements, as Matrix4.elements.
	value: [16]Real,
}

Matrix_Entry_SIZE :: 144
Matrix_Entry_ALIGN :: 8
Matrix_Entry_STRIDE :: 144

#assert(size_of(Matrix_Entry) == Matrix_Entry_SIZE)
#assert(align_of(Matrix_Entry) == Matrix_Entry_ALIGN)
#assert(offset_of(Matrix_Entry, slot) == 0)
#assert(offset_of(Matrix_Entry, generation) == 4)
#assert(offset_of(Matrix_Entry, role) == 8)
#assert(offset_of(Matrix_Entry, pad) == 12)
#assert(offset_of(Matrix_Entry, value) == 16)

// One chunk of a commit buffer matrix list (entries are applied in order).
Matrix_List_Chunk :: struct #align (64) {
	// Entries.
	entries: [MATRIX_LIST_CHUNK]Matrix_Entry,
}

Matrix_List_Chunk_SIZE :: 147456
Matrix_List_Chunk_ALIGN :: 64
Matrix_List_Chunk_STRIDE :: 147456

#assert(size_of(Matrix_List_Chunk) == Matrix_List_Chunk_SIZE)
#assert(align_of(Matrix_List_Chunk) == Matrix_List_Chunk_ALIGN)
#assert(offset_of(Matrix_List_Chunk, entries) == 0)

// One step of the GPU buffer work of a commit, applied in order while the engine owns the buffer.
Upload_Entry :: struct {
	// What to do.
	op: Upload_Op,
	// Attribute handle (global slot + 1).
	attribute: u32,
	// Generation of the slot this entry is for.
	generation: u32,
	// Write: byte size the GPU buffer must have (multiple of 4).
	buffer_size: u32,
	// Write: byte offset in the GPU buffer (multiple of 4).
	dst_offset: u32,
	// Write: byte address of the staged bytes (inside this buffer's staging chunks).
	src: u32,
	// Write: bytes to copy (multiple of 4).
	size: u32,
	// Unused.
	pad: u32,
}

Upload_Entry_SIZE :: 32
Upload_Entry_ALIGN :: 4
Upload_Entry_STRIDE :: 32

#assert(size_of(Upload_Entry) == Upload_Entry_SIZE)
#assert(align_of(Upload_Entry) == Upload_Entry_ALIGN)
#assert(offset_of(Upload_Entry, op) == 0)
#assert(offset_of(Upload_Entry, attribute) == 4)
#assert(offset_of(Upload_Entry, generation) == 8)
#assert(offset_of(Upload_Entry, buffer_size) == 12)
#assert(offset_of(Upload_Entry, dst_offset) == 16)
#assert(offset_of(Upload_Entry, src) == 20)
#assert(offset_of(Upload_Entry, size) == 24)
#assert(offset_of(Upload_Entry, pad) == 28)

// One chunk of a commit buffer upload list.
Upload_List_Chunk :: struct #align (64) {
	// Entries.
	entries: [UPLOAD_LIST_CHUNK]Upload_Entry,
}

Upload_List_Chunk_SIZE :: 32768
Upload_List_Chunk_ALIGN :: 64
Upload_List_Chunk_STRIDE :: 32768

#assert(size_of(Upload_List_Chunk) == Upload_List_Chunk_SIZE)
#assert(align_of(Upload_List_Chunk) == Upload_List_Chunk_ALIGN)
#assert(offset_of(Upload_List_Chunk, entries) == 0)

// Upload bytes main copied out of attribute arrays for one commit buffer; reused once the engine has applied it.
Staging_Chunk :: struct #align (64) {
	// Bytes.
	bytes: [STAGING_CHUNK_BYTES]u8,
}

Staging_Chunk_SIZE :: 1048576
Staging_Chunk_ALIGN :: 64
Staging_Chunk_STRIDE :: 1048576

#assert(size_of(Staging_Chunk) == Staging_Chunk_SIZE)
#assert(align_of(Staging_Chunk) == Staging_Chunk_ALIGN)
#assert(offset_of(Staging_Chunk, bytes) == 0)

// Engine-to-main ring: geometries the renderer met with released attributes (after dispose()), which main rewrites and re-uploads on its next render. Single producer (engine), single consumer (main).
Geometry_Requests :: struct {
	// Entries ever written (engine stores after writing the entry).
	head: u32,
	// Entries ever consumed (main stores after reading).
	tail: u32,
	// Geometry handles at index (n % capacity).
	handles: [GEOMETRY_REQUEST_CAPACITY]u32,
}

Geometry_Requests_SIZE :: 1032
Geometry_Requests_ALIGN :: 4
Geometry_Requests_STRIDE :: 1032

#assert(size_of(Geometry_Requests) == Geometry_Requests_SIZE)
#assert(align_of(Geometry_Requests) == Geometry_Requests_ALIGN)
#assert(offset_of(Geometry_Requests, head) == 0)
#assert(offset_of(Geometry_Requests, tail) == 4)
#assert(offset_of(Geometry_Requests, handles) == 8)

// Chunks of one pool. The engine instance allocates chunks up to `wanted` and publishes each address before bumping `chunk_count` (both atomics).
Pool_Table :: struct {
	// Chunks whose address is published (engine writes).
	chunk_count: u32,
	// Chunks main asks for (main writes); the engine grows toward it on its next wake.
	wanted: u32,
	// Byte address of each chunk.
	chunks: [MAX_POOL_CHUNKS]u32,
}

Pool_Table_SIZE :: 1032
Pool_Table_ALIGN :: 4
Pool_Table_STRIDE :: 1032

#assert(size_of(Pool_Table) == Pool_Table_SIZE)
#assert(align_of(Pool_Table) == Pool_Table_ALIGN)
#assert(offset_of(Pool_Table, chunk_count) == 0)
#assert(offset_of(Pool_Table, wanted) == 4)
#assert(offset_of(Pool_Table, chunks) == 8)

// Every pool table, indexed by Pool_Kind.
Pools :: struct {
	// Tables.
	tables: [POOL_KIND_COUNT]Pool_Table,
}

Pools_SIZE :: 11352
Pools_ALIGN :: 4
Pools_STRIDE :: 11352

#assert(size_of(Pools) == Pools_SIZE)
#assert(align_of(Pools) == Pools_ALIGN)
#assert(offset_of(Pools, tables) == 0)

// One commit: the frame record, the update roots and matrix entries; dirty records sit in each chunk (snap/dirty of this buffer index).
Commit_Buffer :: struct #align (64) {
	// Moved only with atomics, by the owner the protocol names.
	state: Commit_State,
	// Id of the newest commit merged into this buffer.
	commit: u32,
	// Matrix entries used (in this buffer's matrix-list chunks).
	matrix_count: u32,
	// Entries used in update_roots.
	update_count: u32,
	// Object handles whose subtree the engine runs the deferred world-matrix update on, in order.
	update_roots: [MAX_UPDATE_ROOTS]u32,
	// Generation of each update root.
	update_generations: [MAX_UPDATE_ROOTS]u32,
	// The newest frame record merged into this buffer.
	frame: Frame_Record,
	// Upload entries used (in this buffer's upload-list chunks); the engine zeroes it after applying.
	upload_count: u32,
	// Bytes used of this buffer's staging chunks (chunk = used / STAGING_CHUNK_BYTES); the engine zeroes it after applying.
	staging_used: u32,
}

Commit_Buffer_SIZE :: 512
Commit_Buffer_ALIGN :: 64
Commit_Buffer_STRIDE :: 512

#assert(size_of(Commit_Buffer) == Commit_Buffer_SIZE)
#assert(align_of(Commit_Buffer) == Commit_Buffer_ALIGN)
#assert(offset_of(Commit_Buffer, state) == 0)
#assert(offset_of(Commit_Buffer, commit) == 4)
#assert(offset_of(Commit_Buffer, matrix_count) == 8)
#assert(offset_of(Commit_Buffer, update_count) == 12)
#assert(offset_of(Commit_Buffer, update_roots) == 16)
#assert(offset_of(Commit_Buffer, update_generations) == 32)
#assert(offset_of(Commit_Buffer, frame) == 48)
#assert(offset_of(Commit_Buffer, upload_count) == 456)
#assert(offset_of(Commit_Buffer, staging_used) == 460)

// The frame channel between main and the engine thread.
Channel :: struct #align (64) {
	// Id of the newest published commit.
	published: u32,
	// Bumped and notified by main after every commit and pool request; the engine thread waits on this word.
	wake: u32,
	// Id of the newest commit the engine has rendered; main may await it.
	presented: u32,
	// Diagnostics: engine frames rendered (commits merged before rendering count once).
	frames: u32,
	// renderer.info.render.calls of the newest rendered frame (engine writes).
	render_calls: u32,
	// renderer.info.render.triangles of the newest rendered frame (engine writes; fractional like three for counts that are not multiples of 3).
	render_triangles: f64,
	// Diagnostics: engine-thread ms spent applying commits in the last frame (unsynchronised).
	apply_ms: f64,
	// Diagnostics: engine-thread ms spent in frame_render in the last frame (unsynchronised).
	render_ms: f64,
	// Commit buffers; ownership follows each state word.
	buffers: [COMMIT_BUFFER_COUNT]Commit_Buffer,
}

Channel_SIZE :: 1088
Channel_ALIGN :: 64
Channel_STRIDE :: 1088

#assert(size_of(Channel) == Channel_SIZE)
#assert(align_of(Channel) == Channel_ALIGN)
#assert(offset_of(Channel, published) == 0)
#assert(offset_of(Channel, wake) == 4)
#assert(offset_of(Channel, presented) == 8)
#assert(offset_of(Channel, frames) == 12)
#assert(offset_of(Channel, render_calls) == 16)
#assert(offset_of(Channel, render_triangles) == 24)
#assert(offset_of(Channel, apply_ms) == 32)
#assert(offset_of(Channel, render_ms) == 40)
#assert(offset_of(Channel, buffers) == 64)

// The query instance's only writable engine slot: results of query_* calls.
Query_Out :: struct {
	// Result values; meaning per query entry point.
	values: [16]Real,
}

Query_Out_SIZE :: 128
Query_Out_ALIGN :: 8
Query_Out_STRIDE :: 128

#assert(size_of(Query_Out) == Query_Out_SIZE)
#assert(align_of(Query_Out) == Query_Out_ALIGN)
#assert(offset_of(Query_Out, values) == 0)
