// GENERATED FILE, DO NOT EDIT. Source: tools/layout/schema.ts. Regenerate with `pnpm layout`.

/** Slots per pool chunk (a power of two); global slot g lives in chunk g / CHUNK_SLOTS. */
export const CHUNK_SLOTS = 4096;
/** u32 words of one group dirty bitmap. */
export const CHUNK_WORDS = 128;
/** Chunks a pool may grow to (256 object chunks = 1M objects). */
export const MAX_POOL_CHUNKS = 256;
/** Members of Pool_Kind. */
export const POOL_KIND_COUNT = 11;
/** Matrix entries per matrix-list chunk. */
export const MATRIX_LIST_CHUNK = 1024;
/** World-matrix update roots one commit buffer can carry (merged commits accumulate them). */
export const MAX_UPDATE_ROOTS = 4;
/** Bytes per staging chunk; one upload piece never spans two chunks (js/src/runtime/uploads.ts). */
export const STAGING_CHUNK_BYTES = 1048576;
/** Upload entries per upload-list chunk. */
export const UPLOAD_LIST_CHUNK = 1024;
/** Entries of the engine-to-main geometry request ring. */
export const GEOMETRY_REQUEST_CAPACITY = 256;
/** Commit buffers in the frame channel (js/src/runtime/frame-protocol.ts). */
export const COMMIT_BUFFER_COUNT = 2;
/** Bytes of the main-thread query instance stack. */
export const QUERY_STACK_SIZE = 262144;
/** Bytes reserved for the query instance TLS block. */
export const QUERY_TLS_CAPACITY = 4096;
/** Members of Vertex_Attribute (vertex views per geometry record). */
export const VERTEX_ATTRIBUTE_COUNT = 4;

/** Scalar of facade-visible transforms (S9): f64 so reads match Three.js doubles; the renderer derives f32 GPU data camera-relative. */
export const Real = { type: 'f64', array: 'Float64Array', bytes: 8 } as const;

/** What an object slot represents; selects how the renderer treats it. */
export const Object_Kind = {
  /** Free slot. */ None: 0,
  /** Plain Object3D / Group. */ Object: 1,
  Scene: 2,
  Mesh: 3,
  Camera: 4,
} as const;

/** Bits of Object_Node.flags. */
export const Node_Flag = {
  /** Object3D.visible. */ Visible: 1,
  /** Object3D.matrixAutoUpdate: the node forces world recomputation of its subtree. */ Auto: 2,
  /** Object3D.matrixWorldAutoUpdate: a forced node recomputes its world matrix. */ World_Auto: 4,
  /** The local matrix comes from main (matrix list) instead of composing position/quaternion/scale (manual matrix or pivot). */ Local_From_Main: 8,
  /** Mesh with a material array: `material` is a List handle (one entry per array element) and every geometry group draws with its element. */ Material_Array: 16,
  /** Object3D.frustumCulled. */ Frustum_Culled: 32,
  /** Group (isGroup): its renderOrder becomes the groupOrder of its subtree when it passes the layers test. */ Group: 64,
} as const;

/** Index into Pools.tables. */
export const Pool_Kind = {
  Object: 0,
  Material: 1,
  Geometry: 2,
  /** Matrix list chunks of commit buffer 0. */ Matrix_List_0: 3,
  /** Matrix list chunks of commit buffer 1. */ Matrix_List_1: 4,
  Attribute: 5,
  /** Staging chunks (upload bytes) of commit buffer 0. */ Staging_0: 6,
  /** Staging chunks of commit buffer 1. */ Staging_1: 7,
  /** Upload-list chunks of commit buffer 0. */ Upload_List_0: 8,
  /** Upload-list chunks of commit buffer 1. */ Upload_List_1: 9,
  List: 10,
} as const;

/** GPU vertex format of an attribute view (array type x itemSize); None = the engine cannot draw it yet. */
export const Vertex_Format = {
  None: 0,
  Float32x2: 1,
  Float32x3: 2,
  Float32x4: 3,
  Float32: 4,
  Unorm8x2: 5,
  Unorm8x4: 6,
  Snorm8x2: 7,
  Snorm8x4: 8,
  Unorm16x2: 9,
  Unorm16x4: 10,
  Snorm16x2: 11,
  Snorm16x4: 12,
} as const;

/** GPU index format of an index attribute; None = not indexed (or a format the engine cannot draw). */
export const Index_Format = {
  None: 0,
  Uint16: 1,
  Uint32: 2,
} as const;

/** Vertex inputs a geometry record names (index into Geometry_Record.attributes); the built-in shaders use these locations. */
export const Vertex_Attribute = {
  Position: 0,
  Normal: 1,
  Uv: 2,
  Color: 3,
} as const;

/** Which built-in shader a material record selects (core/render/shaderlib). */
export const Material_Kind = {
  /** A material class the engine cannot draw yet: skipped. */ Unsupported: 0,
  /** MeshBasicMaterial. */ Basic: 1,
} as const;

/** Bits of Material_Record.flags. Variant_* bits are latched by main at material.version changes (three compiles them into the program); the others are read every frame. */
export const Material_Flag = {
  Transparent: 1,
  Depth_Test: 2,
  Depth_Write: 4,
  Color_Write: 8,
  Visible: 16,
  Alpha_To_Coverage: 32,
  /** Blend-state part of material.premultipliedAlpha. */ Premultiplied_Alpha: 64,
  Polygon_Offset: 128,
  Stencil_Write: 256,
  Force_Single_Pass: 512,
  Allow_Override: 1024,
  /** material.vertexColors. */ Variant_Vertex_Colors: 2048,
  /** material.fog. */ Variant_Fog: 4096,
  /** material.alphaTest > 0 (USE_ALPHATEST). */ Variant_Alpha_Test: 8192,
  /** transparent false, NormalBlending, no alphaToCoverage (OPAQUE: alpha written as 1). */ Variant_Opaque: 16384,
  /** PREMULTIPLIED_ALPHA: the shader multiplies rgb by alpha. */ Variant_Premultiplied_Alpha: 32768,
  /** ALPHA_TO_COVERAGE: the alpha test becomes a smoothstep. */ Variant_Alpha_To_Coverage: 65536,
} as const;

/** three's side constants. */
export const Side = {
  Front: 0,
  Back: 1,
  Double: 2,
} as const;

/** three's blending constants. */
export const Blending = {
  No: 0,
  Normal: 1,
  Additive: 2,
  Subtractive: 3,
  Multiply: 4,
  Custom: 5,
} as const;

/** three's blend equation constants. */
export const Blend_Equation = {
  Add: 100,
  Subtract: 101,
  Reverse_Subtract: 102,
  Min: 103,
  Max: 104,
} as const;

/** three's blend factor constants. */
export const Blend_Factor = {
  Zero: 200,
  One: 201,
  Src_Color: 202,
  One_Minus_Src_Color: 203,
  Src_Alpha: 204,
  One_Minus_Src_Alpha: 205,
  Dst_Alpha: 206,
  One_Minus_Dst_Alpha: 207,
  Dst_Color: 208,
  One_Minus_Dst_Color: 209,
  Src_Alpha_Saturate: 210,
  Constant_Color: 211,
  One_Minus_Constant_Color: 212,
  Constant_Alpha: 213,
  One_Minus_Constant_Alpha: 214,
} as const;

/** three's depth function constants. */
export const Depth_Func = {
  Never: 0,
  Always: 1,
  Less: 2,
  Less_Equal: 3,
  Equal: 4,
  Greater_Equal: 5,
  Greater: 6,
  Not_Equal: 7,
} as const;

/** three's stencil function constants. */
export const Stencil_Func = {
  Never: 512,
  Less: 513,
  Equal: 514,
  Less_Equal: 515,
  Greater: 516,
  Not_Equal: 517,
  Greater_Equal: 518,
  Always: 519,
} as const;

/** three's stencil operation constants. */
export const Stencil_Op = {
  Zero: 0,
  Invert: 5386,
  Keep: 7680,
  Replace: 7681,
  Increment: 7682,
  Decrement: 7683,
  Increment_Wrap: 34055,
  Decrement_Wrap: 34056,
} as const;

/** scene.fog: none, Fog (linear) or FogExp2. */
export const Fog_Kind = {
  None: 0,
  Linear: 1,
  Exp2: 2,
} as const;

/** three's coordinate system constants: the clip-space depth range camera.projectionMatrix was built for. */
export const Coordinate_System = {
  /** z in [-w, w]. */ WebGL: 2000,
  /** z in [0, w]. */ WebGPU: 2001,
} as const;

/** Which three renderer the facade reproduces; selects color pipeline, depth-test and sort rules (core/render/facade.odin). */
export const Facade = {
  /** WebGLRenderer. */ WebGL: 0,
  /** WebGPURenderer (three/webgpu). */ WebGPU: 1,
} as const;

/** renderer.outputColorSpace as a transfer function from the linear working space. */
export const Output_Transfer = {
  Linear: 0,
  SRGB: 1,
} as const;

/** Canvas compositing of the drawing buffer. */
export const Alpha_Mode = {
  Opaque: 0,
  Premultiplied: 1,
} as const;

/** Bits of Frame_Record.flags. */
export const Frame_Flag = {
  /** camera.reversedDepth: depth cleared to 0, depth functions flipped. */ Reversed_Depth: 1,
  /** renderer.sortObjects. */ Sort_Objects: 2,
  Scissor_Test: 4,
  /** Clear color before drawing (autoClear/autoClearColor, a Color background, or clear()). */ Clear_Color: 8,
  Clear_Depth: 16,
  Clear_Stencil: 32,
  /** The drawing buffer has depth (constructor `depth`). */ Depth_Buffer: 64,
  /** The drawing buffer has stencil (constructor `stencil`). */ Stencil_Buffer: 128,
} as const;

/** What an upload entry asks of the GPU buffer of an attribute slot. */
export const Upload_Op = {
  /** Unused entry. */ None: 0,
  /** Copy staged bytes into the buffer, (re)creating it at buffer_size for a new generation or size. */ Write: 1,
  /** Free the buffer of this generation (dispose, collection, or a replaced attribute). */ Release: 2,
} as const;

/** Which matrix state a matrix entry carries. */
export const Matrix_Role = {
  /** Object3D.matrix. */ Local: 0,
  /** Object3D.matrixWorld. */ World: 1,
} as const;

/** Commit buffer ownership states (frame-protocol.ts owns the transition table). Free is the .bss default. */
export const Commit_State = {
  /** Owned by main, empty. */ Free: 0,
  /** Owned by main, being filled. */ Writing: 1,
  /** Published; whoever wins the CAS owns it. */ Ready: 2,
  /** Owned by the engine, being applied. */ Reading: 3,
} as const;

/** GPU device acquisition phase reported through locus_host.gpu_phase_changed. */
export const Gpu_Phase = {
  Idle: 0,
  Requesting_Adapter: 1,
  Requesting_Device: 2,
  Ready: 3,
  Failed: 4,
} as const;

/** Which copy a test probe reads. */
export const Probe_Source = {
  /** The render copy (what the frame protocol delivered). */ Render: 0,
  /** Main's live copy, read with no protocol: the negative control. */ Live: 1,
} as const;

/** Per-frame renderer inputs written by renderer.render(): scene, camera, targets, clear, fog and output state. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Frame_Record = {
  size: 408,
  align: 8,
  stride: 408,
  fields: {
    /** Object handle (global slot + 1) of the scene; 0 = none. */
    scene: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Generation the scene slot must have. */
    scene_generation: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Object handle of the camera; 0 = none. */
    camera: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Generation the camera slot must have. */
    camera_generation: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Drawing-buffer width in device pixels. */
    width: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Drawing-buffer height in device pixels. */
    height: { offset: 20, index: 5, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Renderer class the facade reproduces. */
    facade: { offset: 24, index: 6, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** renderer.outputColorSpace. */
    output: { offset: 28, index: 7, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Canvas alpha mode (constructor alpha / premultipliedAlpha). */
    alpha_mode: { offset: 32, index: 8, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** camera.coordinateSystem (depth range of `projection`). */
    coordinate_system: { offset: 36, index: 9, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Frame_Flag bits. */
    flags: { offset: 40, index: 10, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** MSAA sample count (1 or 4). */
    samples: { offset: 44, index: 11, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** camera.layers.mask. */
    camera_layers: { offset: 48, index: 12, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Material handle of scene.overrideMaterial; 0 = none. */
    override_material: { offset: 52, index: 13, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** scene.fog kind. */
    fog: { offset: 56, index: 14, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** renderer.getClearStencil(). */
    clear_stencil: { offset: 60, index: 15, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** rgba as the target stores it (encoded for the target, premultiplied where three premultiplies). */
    clear_color: { offset: 64, index: 16, bytes: 16, type: 'f32', array: 'Float32Array', length: 4 },
    /** x, y (from the top-left), width, height in device pixels. */
    viewport: { offset: 80, index: 20, bytes: 16, type: 'f32', array: 'Float32Array', length: 4 },
    /** x, y (from the top-left), width, height in device pixels. */
    scissor: { offset: 96, index: 24, bytes: 16, type: 'f32', array: 'Float32Array', length: 4 },
    /** Fog color in the space the shader mixes in (rgb; a unused). */
    fog_color: { offset: 112, index: 28, bytes: 16, type: 'f32', array: 'Float32Array', length: 4 },
    /** near, far, density, 0. */
    fog_params: { offset: 128, index: 32, bytes: 16, type: 'f32', array: 'Float32Array', length: 4 },
    /** Depth clear value (already flipped for a reversed depth buffer). */
    clear_depth: { offset: 144, index: 36, bytes: 4, type: 'f32', array: 'Float32Array' },
    /** Unused. */
    pad: { offset: 148, index: 37, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** camera.projectionMatrix (column-major). */
    projection: { offset: 152, index: 19, bytes: 128, type: 'f64', array: 'Float64Array', length: 16 },
    /** camera.matrixWorldInverse (column-major). */
    view: { offset: 280, index: 35, bytes: 128, type: 'f64', array: 'Float64Array', length: 16 },
  },
} as const;

/** Object3D.position. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Object_Position = {
  size: 24,
  align: 8,
  stride: 24,
  fields: {
    /** x, y, z. */
    value: { offset: 0, index: 0, bytes: 24, type: 'f64', array: 'Float64Array', length: 3 },
  },
} as const;

/** Object3D.quaternion. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Object_Quaternion = {
  size: 32,
  align: 8,
  stride: 32,
  fields: {
    /** x, y, z, w. */
    value: { offset: 0, index: 0, bytes: 32, type: 'f64', array: 'Float64Array', length: 4 },
  },
} as const;

/** Object3D.scale. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Object_Scale = {
  size: 24,
  align: 8,
  stride: 24,
  fields: {
    /** x, y, z. */
    value: { offset: 0, index: 0, bytes: 24, type: 'f64', array: 'Float64Array', length: 3 },
  },
} as const;

/** Object3D links and flags. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Object_Node = {
  size: 48,
  align: 8,
  stride: 48,
  fields: {
    /** What the slot represents; None for a free slot. */
    kind: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Bumped each time the slot is released; links name the generation they expect. */
    generation: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Parent object handle (global slot + 1); 0 = no parent. */
    parent: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Generation of the parent slot; a mismatch means the parent died (no parent). */
    parent_generation: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Node_Flag bits. */
    flags: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Geometry handle (Mesh only). */
    geometry: { offset: 20, index: 5, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Material handle, or List handle of the material array with Node_Flag.Material_Array (Mesh only). */
    material: { offset: 24, index: 6, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Object3D.id (the render-list sort tie-break). */
    id: { offset: 28, index: 7, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Object3D.layers.mask. */
    layers: { offset: 32, index: 8, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Object3D.renderOrder. */
    render_order: { offset: 40, index: 5, bytes: 8, type: 'f64', array: 'Float64Array' },
  },
} as const;

/** Material state the render list and pipelines read (js/src/renderers/material-binding.ts writes it). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Material_Record = {
  size: 128,
  align: 4,
  stride: 128,
  fields: {
    /** Bumped each time main rewrites the record (the engine re-uploads its uniforms). */
    revision: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Built-in shader. */
    kind: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Material_Flag bits. */
    flags: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.side. */
    side: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.blending. */
    blending: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.blendSrc. */
    blend_src: { offset: 20, index: 5, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.blendDst. */
    blend_dst: { offset: 24, index: 6, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.blendEquation. */
    blend_equation: { offset: 28, index: 7, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.blendSrcAlpha, or blendSrc when null. */
    blend_src_alpha: { offset: 32, index: 8, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.blendDstAlpha, or blendDst when null. */
    blend_dst_alpha: { offset: 36, index: 9, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.blendEquationAlpha, or blendEquation when null. */
    blend_equation_alpha: { offset: 40, index: 10, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.depthFunc. */
    depth_func: { offset: 44, index: 11, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.stencilFunc. */
    stencil_func: { offset: 48, index: 12, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.stencilRef. */
    stencil_ref: { offset: 52, index: 13, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.stencilFuncMask. */
    stencil_func_mask: { offset: 56, index: 14, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.stencilWriteMask. */
    stencil_write_mask: { offset: 60, index: 15, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.stencilFail. */
    stencil_fail: { offset: 64, index: 16, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.stencilZFail. */
    stencil_zfail: { offset: 68, index: 17, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.stencilZPass. */
    stencil_zpass: { offset: 72, index: 18, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** material.id (WebGL opaque sort key). */
    id: { offset: 76, index: 19, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Linear working-space diffuse rgb and opacity. */
    color: { offset: 80, index: 20, bytes: 16, type: 'f32', array: 'Float32Array', length: 4 },
    /** material.blendColor rgb and blendAlpha. */
    blend_color: { offset: 96, index: 24, bytes: 16, type: 'f32', array: 'Float32Array', length: 4 },
    /** material.alphaTest. */
    alpha_test: { offset: 112, index: 28, bytes: 4, type: 'f32', array: 'Float32Array' },
    /** material.polygonOffsetFactor. */
    polygon_offset_factor: { offset: 116, index: 29, bytes: 4, type: 'f32', array: 'Float32Array' },
    /** material.polygonOffsetUnits. */
    polygon_offset_units: { offset: 120, index: 30, bytes: 4, type: 'f32', array: 'Float32Array' },
    /** material.transmission (0 for classes without it): > 0 sorts into the transmissive list. */
    transmission: { offset: 124, index: 31, bytes: 4, type: 'f32', array: 'Float32Array' },
  },
} as const;

/** Where one vertex attribute of a geometry sits in the GPU buffer of its data source. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Vertex_View = {
  size: 24,
  align: 4,
  stride: 24,
  fields: {
    /** Attribute handle (global slot + 1) of the data source; 0 = the geometry has no such attribute. */
    attribute: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Generation the attribute slot must have. */
    generation: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** GPU format of one item (None: not drawable yet). */
    format: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Byte offset of the first item (interleaved views). */
    offset: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Bytes between consecutive items. */
    stride: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** attribute.itemSize (vertex colors: 3 = rgb, 4 = rgba). */
    item_size: { offset: 20, index: 5, bytes: 4, type: 'u32', array: 'Uint32Array' },
  },
} as const;

/** What the renderer draws of a BufferGeometry: vertex views, index, groups, draw range and bounding sphere (core/geometry-binding.ts writes it). Attribute handles carry the generation they expect; a mismatch means the attribute was released. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Geometry_Record = {
  size: 168,
  align: 8,
  stride: 168,
  fields: {
    /** Bumped each time main rewrites the record; the engine requests a rewrite at most once per revision. */
    revision: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Attribute handle of the index; 0 = non-indexed. */
    index: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Generation the index attribute slot must have. */
    index_generation: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Index format (None with a nonzero index: not drawable yet). */
    index_format: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** groups.length. */
    groups: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** List handle of groups[0] (entries: start, count, value = materialIndex); 0 = no groups. */
    group_list: { offset: 20, index: 5, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** By Vertex_Attribute. */
    attributes: { offset: 24, bytes: 96, record: 'Vertex_View', stride: 24, length: 4 },
    /** drawRange.start. */
    draw_start: { offset: 120, index: 15, bytes: 8, type: 'f64', array: 'Float64Array' },
    /** drawRange.count (Infinity by default). */
    draw_count: { offset: 128, index: 16, bytes: 8, type: 'f64', array: 'Float64Array' },
    /** boundingSphere center x, y, z and radius (computed as three computes it on first culling). */
    bounds: { offset: 136, index: 17, bytes: 32, type: 'f64', array: 'Float64Array', length: 4 },
  },
} as const;

/** One attribute data source (BufferAttribute or InterleavedBuffer) the engine keeps a GPU buffer for. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Attribute_Record = {
  size: 16,
  align: 8,
  stride: 16,
  fields: {
    /** Bumped each time the slot is released; geometry records name the generation they expect. */
    generation: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Unused. */
    pad: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** The source's `count` (items; may be fractional, as in three). */
    count: { offset: 8, index: 1, bytes: 8, type: 'f64', array: 'Float64Array' },
  },
} as const;

/** One entry of a linked list (pool List): a geometry group, or one element of a mesh material array. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const List_Entry = {
  size: 24,
  align: 8,
  stride: 24,
  fields: {
    /** Group start. */
    start: { offset: 0, index: 0, bytes: 8, type: 'f64', array: 'Float64Array' },
    /** Group count (may be Infinity). */
    count: { offset: 8, index: 1, bytes: 8, type: 'f64', array: 'Float64Array' },
    /** Group materialIndex, or a material handle (0 = undefined element). */
    value: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** List handle of the next entry; 0 = last. */
    next: { offset: 20, index: 5, bytes: 4, type: 'u32', array: 'Uint32Array' },
  },
} as const;

/** Dirty bitmap of one group of one chunk: bit s of word s / 32 = slot s. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Group_Bits = {
  size: 512,
  align: 4,
  stride: 512,
  fields: {
    /** Bits. */
    words: { offset: 0, index: 0, bytes: 512, type: 'u32', array: 'Uint32Array', length: 128 },
  },
} as const;

/** One copy of a Object chunk's records, group by group. Object3D state: local transform groups and the node (kind, links, flags). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Object_Groups = {
  size: 524288,
  align: 8,
  stride: 524288,
  fields: {
    /** Slot s at index s. */
    position: { offset: 0, bytes: 98304, record: 'Object_Position', stride: 24, length: 4096 },
    /** Slot s at index s. */
    quaternion: { offset: 98304, bytes: 131072, record: 'Object_Quaternion', stride: 32, length: 4096 },
    /** Slot s at index s. */
    scale: { offset: 229376, bytes: 98304, record: 'Object_Scale', stride: 24, length: 4096 },
    /** Slot s at index s. */
    node: { offset: 327680, bytes: 196608, record: 'Object_Node', stride: 48, length: 4096 },
  },
} as const;

/** Per-group dirty bitmaps of a Object chunk for one commit buffer. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Object_Dirty = {
  size: 2048,
  align: 4,
  stride: 2048,
  fields: {
    /** Dirty slots of `position`. */
    position: { offset: 0, bytes: 512, record: 'Group_Bits', stride: 512 },
    /** Dirty slots of `quaternion`. */
    quaternion: { offset: 512, bytes: 512, record: 'Group_Bits', stride: 512 },
    /** Dirty slots of `scale`. */
    scale: { offset: 1024, bytes: 512, record: 'Group_Bits', stride: 512 },
    /** Dirty slots of `node`. */
    node: { offset: 1536, bytes: 512, record: 'Group_Bits', stride: 512 },
  },
} as const;

/** A chunk of Object slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Object_Chunk = {
  size: 2101248,
  align: 64,
  stride: 2101248,
  fields: {
    /** Main thread writes (facades, binding); read by commit and by the query instance. */
    live: { offset: 0, bytes: 524288, record: 'Object_Groups', stride: 524288 },
    /** Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer). */
    snap: { offset: 524288, bytes: 1048576, record: 'Object_Groups', stride: 524288, length: 2 },
    /** Engine thread only: what the renderer draws. */
    render: { offset: 1572864, bytes: 524288, record: 'Object_Groups', stride: 524288 },
    /** Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it. */
    dirty: { offset: 2097152, bytes: 4096, record: 'Object_Dirty', stride: 2048, length: 2 },
  },
} as const;

/** One copy of a Material chunk's records, group by group. Material state. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Material_Groups = {
  size: 524288,
  align: 4,
  stride: 524288,
  fields: {
    /** Slot s at index s. */
    record: { offset: 0, bytes: 524288, record: 'Material_Record', stride: 128, length: 4096 },
  },
} as const;

/** Per-group dirty bitmaps of a Material chunk for one commit buffer. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Material_Dirty = {
  size: 512,
  align: 4,
  stride: 512,
  fields: {
    /** Dirty slots of `record`. */
    record: { offset: 0, bytes: 512, record: 'Group_Bits', stride: 512 },
  },
} as const;

/** A chunk of Material slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Material_Chunk = {
  size: 2098176,
  align: 64,
  stride: 2098176,
  fields: {
    /** Main thread writes (facades, binding); read by commit and by the query instance. */
    live: { offset: 0, bytes: 524288, record: 'Material_Groups', stride: 524288 },
    /** Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer). */
    snap: { offset: 524288, bytes: 1048576, record: 'Material_Groups', stride: 524288, length: 2 },
    /** Engine thread only: what the renderer draws. */
    render: { offset: 1572864, bytes: 524288, record: 'Material_Groups', stride: 524288 },
    /** Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it. */
    dirty: { offset: 2097152, bytes: 1024, record: 'Material_Dirty', stride: 512, length: 2 },
  },
} as const;

/** One copy of a Geometry chunk's records, group by group. Geometry state. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Geometry_Groups = {
  size: 688128,
  align: 8,
  stride: 688128,
  fields: {
    /** Slot s at index s. */
    record: { offset: 0, bytes: 688128, record: 'Geometry_Record', stride: 168, length: 4096 },
  },
} as const;

/** Per-group dirty bitmaps of a Geometry chunk for one commit buffer. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Geometry_Dirty = {
  size: 512,
  align: 4,
  stride: 512,
  fields: {
    /** Dirty slots of `record`. */
    record: { offset: 0, bytes: 512, record: 'Group_Bits', stride: 512 },
  },
} as const;

/** A chunk of Geometry slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Geometry_Chunk = {
  size: 2753536,
  align: 64,
  stride: 2753536,
  fields: {
    /** Main thread writes (facades, binding); read by commit and by the query instance. */
    live: { offset: 0, bytes: 688128, record: 'Geometry_Groups', stride: 688128 },
    /** Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer). */
    snap: { offset: 688128, bytes: 1376256, record: 'Geometry_Groups', stride: 688128, length: 2 },
    /** Engine thread only: what the renderer draws. */
    render: { offset: 2064384, bytes: 688128, record: 'Geometry_Groups', stride: 688128 },
    /** Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it. */
    dirty: { offset: 2752512, bytes: 1024, record: 'Geometry_Dirty', stride: 512, length: 2 },
  },
} as const;

/** One copy of a Attribute chunk's records, group by group. GPU buffer state of one attribute data source (BufferAttribute or InterleavedBuffer). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Attribute_Groups = {
  size: 65536,
  align: 8,
  stride: 65536,
  fields: {
    /** Slot s at index s. */
    record: { offset: 0, bytes: 65536, record: 'Attribute_Record', stride: 16, length: 4096 },
  },
} as const;

/** Per-group dirty bitmaps of a Attribute chunk for one commit buffer. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Attribute_Dirty = {
  size: 512,
  align: 4,
  stride: 512,
  fields: {
    /** Dirty slots of `record`. */
    record: { offset: 0, bytes: 512, record: 'Group_Bits', stride: 512 },
  },
} as const;

/** A chunk of Attribute slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Attribute_Chunk = {
  size: 263168,
  align: 64,
  stride: 263168,
  fields: {
    /** Main thread writes (facades, binding); read by commit and by the query instance. */
    live: { offset: 0, bytes: 65536, record: 'Attribute_Groups', stride: 65536 },
    /** Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer). */
    snap: { offset: 65536, bytes: 131072, record: 'Attribute_Groups', stride: 65536, length: 2 },
    /** Engine thread only: what the renderer draws. */
    render: { offset: 196608, bytes: 65536, record: 'Attribute_Groups', stride: 65536 },
    /** Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it. */
    dirty: { offset: 262144, bytes: 1024, record: 'Attribute_Dirty', stride: 512, length: 2 },
  },
} as const;

/** One copy of a List chunk's records, group by group. Linked list entries: geometry groups and the material arrays of meshes. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const List_Groups = {
  size: 98304,
  align: 8,
  stride: 98304,
  fields: {
    /** Slot s at index s. */
    entry: { offset: 0, bytes: 98304, record: 'List_Entry', stride: 24, length: 4096 },
  },
} as const;

/** Per-group dirty bitmaps of a List chunk for one commit buffer. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const List_Dirty = {
  size: 512,
  align: 4,
  stride: 512,
  fields: {
    /** Dirty slots of `entry`. */
    entry: { offset: 0, bytes: 512, record: 'Group_Bits', stride: 512 },
  },
} as const;

/** A chunk of List slots (allocated by the engine instance, never moved). Live/snapshots/render share one layout, so commit and apply copy byte runs at fixed offsets. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const List_Chunk = {
  size: 394240,
  align: 64,
  stride: 394240,
  fields: {
    /** Main thread writes (facades, binding); read by commit and by the query instance. */
    live: { offset: 0, bytes: 98304, record: 'List_Groups', stride: 98304 },
    /** Per commit buffer: main writes dirty runs while it owns the buffer; the engine reads them while applying. Main may read them at any time (it is their only writer). */
    snap: { offset: 98304, bytes: 196608, record: 'List_Groups', stride: 98304, length: 2 },
    /** Engine thread only: what the renderer draws. */
    render: { offset: 294912, bytes: 98304, record: 'List_Groups', stride: 98304 },
    /** Per commit buffer: bits set by main while it owns the buffer, cleared by the engine while applying it. */
    dirty: { offset: 393216, bytes: 1024, record: 'List_Dirty', stride: 512, length: 2 },
  },
} as const;

/** A matrix state main set outside a deferred world-matrix update (direct writes, explicit updates, manual matrices). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Matrix_Entry = {
  size: 144,
  align: 8,
  stride: 144,
  fields: {
    /** Global object slot. */
    slot: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Generation of the slot when written; stale entries are skipped. */
    generation: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Which matrix. */
    role: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Unused. */
    pad: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Column-major elements, as Matrix4.elements. */
    value: { offset: 16, index: 2, bytes: 128, type: 'f64', array: 'Float64Array', length: 16 },
  },
} as const;

/** One chunk of a commit buffer matrix list (entries are applied in order). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Matrix_List_Chunk = {
  size: 147456,
  align: 64,
  stride: 147456,
  fields: {
    /** Entries. */
    entries: { offset: 0, bytes: 147456, record: 'Matrix_Entry', stride: 144, length: 1024 },
  },
} as const;

/** One step of the GPU buffer work of a commit, applied in order while the engine owns the buffer. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Upload_Entry = {
  size: 32,
  align: 4,
  stride: 32,
  fields: {
    /** What to do. */
    op: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Attribute handle (global slot + 1). */
    attribute: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Generation of the slot this entry is for. */
    generation: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Write: byte size the GPU buffer must have (multiple of 4). */
    buffer_size: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Write: byte offset in the GPU buffer (multiple of 4). */
    dst_offset: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Write: byte address of the staged bytes (inside this buffer's staging chunks). */
    src: { offset: 20, index: 5, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Write: bytes to copy (multiple of 4). */
    size: { offset: 24, index: 6, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Unused. */
    pad: { offset: 28, index: 7, bytes: 4, type: 'u32', array: 'Uint32Array' },
  },
} as const;

/** One chunk of a commit buffer upload list. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Upload_List_Chunk = {
  size: 32768,
  align: 64,
  stride: 32768,
  fields: {
    /** Entries. */
    entries: { offset: 0, bytes: 32768, record: 'Upload_Entry', stride: 32, length: 1024 },
  },
} as const;

/** Upload bytes main copied out of attribute arrays for one commit buffer; reused once the engine has applied it. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Staging_Chunk = {
  size: 1048576,
  align: 64,
  stride: 1048576,
  fields: {
    /** Bytes. */
    bytes: { offset: 0, index: 0, bytes: 1048576, type: 'u8', array: 'Uint8Array', length: 1048576 },
  },
} as const;

/** Engine-to-main ring: geometries the renderer met with released attributes (after dispose()), which main rewrites and re-uploads on its next render. Single producer (engine), single consumer (main). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Geometry_Requests = {
  size: 1032,
  align: 4,
  stride: 1032,
  fields: {
    /** Entries ever written (engine stores after writing the entry). */
    head: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Entries ever consumed (main stores after reading). */
    tail: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Geometry handles at index (n % capacity). */
    handles: { offset: 8, index: 2, bytes: 1024, type: 'u32', array: 'Uint32Array', length: 256 },
  },
} as const;

/** Chunks of one pool. The engine instance allocates chunks up to `wanted` and publishes each address before bumping `chunk_count` (both atomics). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Pool_Table = {
  size: 1032,
  align: 4,
  stride: 1032,
  fields: {
    /** Chunks whose address is published (engine writes). */
    chunk_count: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Chunks main asks for (main writes); the engine grows toward it on its next wake. */
    wanted: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Byte address of each chunk. */
    chunks: { offset: 8, index: 2, bytes: 1024, type: 'u32', array: 'Uint32Array', length: 256 },
  },
} as const;

/** Every pool table, indexed by Pool_Kind. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Pools = {
  size: 11352,
  align: 4,
  stride: 11352,
  fields: {
    /** Tables. */
    tables: { offset: 0, bytes: 11352, record: 'Pool_Table', stride: 1032, length: 11 },
  },
} as const;

/** One commit: the frame record, the update roots and matrix entries; dirty records sit in each chunk (snap/dirty of this buffer index). Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Commit_Buffer = {
  size: 512,
  align: 64,
  stride: 512,
  fields: {
    /** Moved only with atomics, by the owner the protocol names. */
    state: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Id of the newest commit merged into this buffer. */
    commit: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Matrix entries used (in this buffer's matrix-list chunks). */
    matrix_count: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Entries used in update_roots. */
    update_count: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Object handles whose subtree the engine runs the deferred world-matrix update on, in order. */
    update_roots: { offset: 16, index: 4, bytes: 16, type: 'u32', array: 'Uint32Array', length: 4 },
    /** Generation of each update root. */
    update_generations: { offset: 32, index: 8, bytes: 16, type: 'u32', array: 'Uint32Array', length: 4 },
    /** The newest frame record merged into this buffer. */
    frame: { offset: 48, bytes: 408, record: 'Frame_Record', stride: 408 },
    /** Upload entries used (in this buffer's upload-list chunks); the engine zeroes it after applying. */
    upload_count: { offset: 456, index: 114, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Bytes used of this buffer's staging chunks (chunk = used / STAGING_CHUNK_BYTES); the engine zeroes it after applying. */
    staging_used: { offset: 460, index: 115, bytes: 4, type: 'u32', array: 'Uint32Array' },
  },
} as const;

/** The frame channel between main and the engine thread. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Channel = {
  size: 1088,
  align: 64,
  stride: 1088,
  fields: {
    /** Id of the newest published commit. */
    published: { offset: 0, index: 0, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Bumped and notified by main after every commit and pool request; the engine thread waits on this word. */
    wake: { offset: 4, index: 1, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Id of the newest commit the engine has rendered; main may await it. */
    presented: { offset: 8, index: 2, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** Diagnostics: engine frames rendered (commits merged before rendering count once). */
    frames: { offset: 12, index: 3, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** renderer.info.render.calls of the newest rendered frame (engine writes). */
    render_calls: { offset: 16, index: 4, bytes: 4, type: 'u32', array: 'Uint32Array' },
    /** renderer.info.render.triangles of the newest rendered frame (engine writes; fractional like three for counts that are not multiples of 3). */
    render_triangles: { offset: 24, index: 3, bytes: 8, type: 'f64', array: 'Float64Array' },
    /** Diagnostics: engine-thread ms spent applying commits in the last frame (unsynchronised). */
    apply_ms: { offset: 32, index: 4, bytes: 8, type: 'f64', array: 'Float64Array' },
    /** Diagnostics: engine-thread ms spent in frame_render in the last frame (unsynchronised). */
    render_ms: { offset: 40, index: 5, bytes: 8, type: 'f64', array: 'Float64Array' },
    /** Commit buffers; ownership follows each state word. */
    buffers: { offset: 64, bytes: 1024, record: 'Commit_Buffer', stride: 512, length: 2 },
  },
} as const;

/** The query instance's only writable engine slot: results of query_* calls. Slot address = base + slot * stride; element index = (base + slot * stride) / BYTES_PER_ELEMENT + field.index. */
export const Query_Out = {
  size: 128,
  align: 8,
  stride: 128,
  fields: {
    /** Result values; meaning per query entry point. */
    values: { offset: 0, index: 0, bytes: 128, type: 'f64', array: 'Float64Array', length: 16 },
  },
} as const;
