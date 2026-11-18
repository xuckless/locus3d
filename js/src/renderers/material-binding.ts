// Binding materials to engine records: which classes the engine draws (MATERIAL_KINDS), how a material's fields map to
// its record (Material_Record in tools/layout/schema.ts), and the per-render sync of every attached material.
//
// Change propagation follows three's renderers: uniforms and render state (color, opacity, alphaTest value, blending,
// side, depth, stencil, polygon offset, colorWrite, transparent, visible) are read every render, so plain property
// writes apply immediately; program features (Material_Flag.Variant_*: vertexColors, fog, alphaTest > 0, OPAQUE,
// premultipliedAlpha, alphaToCoverage) are latched when `material.version` changes (`needsUpdate = true`), as three
// recompiles only then. The sync costs one pass over attached materials per render (not over objects).
//
// Lifetime: node records that name a material hold a reference (objects/mesh-binding.ts counts them); a record is
// freed (slot recycled, the facade detached) once nothing names it and the material was disposed or collected. A
// disposed material still named by a mesh keeps its record, as three re-initializes it on that mesh's next render.
import { Material_Flag, Material_Kind, Material_Record } from '../abi/abi.ts';
import { MultiplyBlending, NormalBlending, SubtractiveBlending } from '../constants.ts';
import type { Material } from '../materials/Material.ts';
import { attachedHandle, DETACHED, type Binding } from '../runtime/binding.ts';
import type { RecordStore } from '../runtime/records.ts';
import { warnOnce } from '../utils.ts';

const F = Material_Record.fields;
const WORDS = Material_Record.stride / 4;

/** Material classes the engine has a shader for, by their three `is*` flag; others are not drawn (warned once). */
const MATERIAL_KINDS: readonly (readonly [flag: string, kind: number])[] = [
  ['isMeshBasicMaterial', Material_Kind.Basic],
];

/** Live render-state flags: material property -> Material_Flag bit. */
const STATE_FLAGS: readonly (readonly [property: string, flag: number])[] = [
  ['transparent', Material_Flag.Transparent],
  ['depthTest', Material_Flag.Depth_Test],
  ['depthWrite', Material_Flag.Depth_Write],
  ['colorWrite', Material_Flag.Color_Write],
  ['visible', Material_Flag.Visible],
  ['alphaToCoverage', Material_Flag.Alpha_To_Coverage],
  ['premultipliedAlpha', Material_Flag.Premultiplied_Alpha],
  ['polygonOffset', Material_Flag.Polygon_Offset],
  ['stencilWrite', Material_Flag.Stencil_Write],
  ['forceSinglePass', Material_Flag.Force_Single_Pass],
  ['allowOverride', Material_Flag.Allow_Override],
];

type AnyMaterial = Material & Record<string, any>;

/** Program features (three's program parameters), latched per material.version. */
const variantFlags = (m: AnyMaterial): number =>
  (m.vertexColors === true ? Material_Flag.Variant_Vertex_Colors : 0)
  | (m.fog === true ? Material_Flag.Variant_Fog : 0)
  | (m.alphaTest > 0 ? Material_Flag.Variant_Alpha_Test : 0)
  | (m.transparent === false && m.blending === NormalBlending && m.alphaToCoverage === false ? Material_Flag.Variant_Opaque : 0)
  | (m.premultipliedAlpha === true ? Material_Flag.Variant_Premultiplied_Alpha : 0)
  | (m.alphaToCoverage === true ? Material_Flag.Variant_Alpha_To_Coverage : 0);

interface Attached {
  ref: WeakRef<AnyMaterial>;
  handle: number;
  /** dispose() was called since the material was last attached. */
  disposed: boolean;
  /** Freed: the slot went back to the pool (the entry leaves `attached` with the next sync). */
  freed: boolean;
  kind: number;
  /** material.version the Variant_* flags were taken at. */
  version: number;
  variant: number;
}

interface StoreMaterials {
  attached: Attached[];
  /** By handle - 1: the attached entry and how many node records name it. */
  byHandle: (Attached | undefined)[];
  refs: number[];
  scratch: ArrayBuffer;
}

const bindings = new WeakMap<object, Binding>();
const stores = new WeakMap<RecordStore, StoreMaterials>();

const materialsOf = (store: RecordStore): StoreMaterials => {
  let s = stores.get(store);
  if (s === undefined) {
    s = { attached: [], byHandle: [], refs: [], scratch: new ArrayBuffer(Material_Record.stride) };
    stores.set(store, s);
  }
  return s;
};

const kindOf = (m: AnyMaterial): number => {
  for (const [flag, kind] of MATERIAL_KINDS) if (m[flag] === true) return kind;
  warnOnce(`locus3d: ${m.type} is not rendered yet (Phase 2: lit and other built-in materials); objects using it are not drawn`);
  return Material_Kind.Unsupported;
};

/** Handle of `material`'s record in `store`, binding it on first use (its record is written by the next sync). */
export const attachMaterial = (material: Material, store: RecordStore): number => {
  const existing = attachedHandle(bindings.get(material) ?? DETACHED, store, 'material');
  const s = materialsOf(store);
  if (existing !== null) {
    const a = s.byHandle[existing - 1]!;
    if (a.disposed) {
      a.disposed = false; // used again after dispose(): three re-initializes it
      material.addEventListener('dispose', onMaterialDispose as never);
    }
    return existing;
  }
  const handle = store.allocate('material');
  bindings.set(material, { state: 'attached', store, handle });
  const m = material as AnyMaterial;
  const a: Attached = { ref: new WeakRef(m), handle, disposed: false, freed: false, kind: kindOf(m), version: m.version, variant: variantFlags(m) };
  s.attached.push(a);
  s.byHandle[handle - 1] = a;
  s.refs[handle - 1] = 0;
  material.addEventListener('dispose', onMaterialDispose as never);
  writeRecord(store, s, a, m);
  return handle;
};

/** Frees `a`'s record if nothing names it and its material was disposed or collected. */
const maybeFree = (store: RecordStore, s: StoreMaterials, a: Attached): void => {
  if (a.freed || s.refs[a.handle - 1] !== 0) return;
  const m = a.ref.deref();
  if (m !== undefined && !a.disposed) return;
  a.freed = true;
  s.byHandle[a.handle - 1] = undefined;
  if (m !== undefined) bindings.delete(m);
  store.allocators.material.release(a.handle - 1);
};

/** Three's renderer listens for 'dispose' on materials it rendered; so do we (same listener semantics). */
function onMaterialDispose(this: Material): void {
  this.removeEventListener('dispose', onMaterialDispose as never);
  const b = bindings.get(this);
  if (b === undefined || b.state !== 'attached') return;
  const s = materialsOf(b.store);
  const a = s.byHandle[b.handle - 1]!;
  a.disposed = true;
  maybeFree(b.store, s, a);
}

/** A node record now names material handle `handle` (0: none). */
export const retainMaterial = (store: RecordStore, handle: number): void => {
  if (handle === 0) return;
  const refs = materialsOf(store).refs;
  refs[handle - 1] = refs[handle - 1]! + 1;
};

/** A node record stopped naming material handle `handle` (0: none); frees it if that was the last reference. */
export const releaseMaterialRef = (store: RecordStore, handle: number): void => {
  if (handle === 0) return;
  const s = materialsOf(store);
  s.refs[handle - 1] = s.refs[handle - 1]! - 1;
  const a = s.byHandle[handle - 1];
  if (a !== undefined) maybeFree(store, s, a);
};

/** Fills the scratch record from `m` and copies it into the live record (bumping its revision) if anything changed. */
const writeRecord = (store: RecordStore, s: StoreMaterials, a: Attached, m: AnyMaterial): void => {
  const u32 = new Uint32Array(s.scratch);
  const f32 = new Float32Array(s.scratch);
  if (m.version !== a.version) {
    a.version = m.version;
    a.variant = variantFlags(m);
  }
  let flags = a.variant;
  for (const [property, flag] of STATE_FLAGS) if (m[property] === true) flags |= flag;
  if (m.premultipliedAlpha !== true && (m.blending === SubtractiveBlending || m.blending === MultiplyBlending)) {
    warnOnce(`locus3d: ${m.blending === SubtractiveBlending ? 'SubtractiveBlending' : 'MultiplyBlending'} requires material.premultipliedAlpha = true (three logs this error); drawn without blending`);
  }
  if (m.dithering === true) warnOnce('locus3d: material.dithering is not supported yet (Phase 2); drawn without dithering');
  if (m.wireframe === true) warnOnce('locus3d: material.wireframe is not supported yet (Phase 2); drawn filled');
  u32[F.kind.index] = a.kind;
  u32[F.flags.index] = flags;
  u32[F.side.index] = m.side;
  u32[F.blending.index] = m.blending;
  u32[F.blend_src.index] = m.blendSrc;
  u32[F.blend_dst.index] = m.blendDst;
  u32[F.blend_equation.index] = m.blendEquation;
  u32[F.blend_src_alpha.index] = m.blendSrcAlpha ?? m.blendSrc;
  u32[F.blend_dst_alpha.index] = m.blendDstAlpha ?? m.blendDst;
  u32[F.blend_equation_alpha.index] = m.blendEquationAlpha ?? m.blendEquation;
  u32[F.depth_func.index] = m.depthFunc;
  u32[F.stencil_func.index] = m.stencilFunc;
  u32[F.stencil_ref.index] = m.stencilRef;
  u32[F.stencil_func_mask.index] = m.stencilFuncMask;
  u32[F.stencil_write_mask.index] = m.stencilWriteMask;
  u32[F.stencil_fail.index] = m.stencilFail;
  u32[F.stencil_zfail.index] = m.stencilZFail;
  u32[F.stencil_zpass.index] = m.stencilZPass;
  u32[F.id.index] = m.id;
  const color = m.color as { r: number; g: number; b: number } | undefined;
  f32.set([color?.r ?? 1, color?.g ?? 1, color?.b ?? 1, m.opacity], F.color.index);
  f32.set([m.blendColor.r, m.blendColor.g, m.blendColor.b, m.blendAlpha], F.blend_color.index);
  f32[F.alpha_test.index] = m.alphaTest;
  f32[F.polygon_offset_factor.index] = m.polygonOffsetFactor;
  f32[F.polygon_offset_units.index] = m.polygonOffsetUnits;
  f32[F.transmission.index] = typeof m.transmission === 'number' ? m.transmission : 0;
  const live = store.address('material', a.handle, 0) / 4;
  const words = store.u32;
  let changed = false;
  for (let i = 1; i < WORDS; i++) {
    if (words[live + i] !== u32[i]) { changed = true; break; }
  }
  if (!changed && words[live + F.revision.index] !== 0) return;
  u32[F.revision.index] = words[live + F.revision.index]! + 1;
  words.set(u32, live);
  store.markDirty('material', a.handle);
};

/** Render step: rewrites every attached material whose fields changed; frees collected ones nothing names any more. */
export const syncMaterials = (store: RecordStore): void => {
  const s = stores.get(store);
  if (s === undefined) return;
  let live = 0;
  for (const a of s.attached) {
    maybeFree(store, s, a);
    if (a.freed) continue;
    s.attached[live++] = a;
    const m = a.ref.deref();
    if (m !== undefined) writeRecord(store, s, a, m);
  }
  s.attached.length = live;
};

/** Test probe: material records in use (attached and not freed) and the material pool's high-water mark. */
export const materialCounts = (store: RecordStore) => ({
  attached: stores.get(store)?.attached.filter((a) => !a.freed).length ?? 0,
  highWater: store.allocators.material.highWater,
});

/** Test probe: the record handle of an attached material, if any. */
export const materialHandle = (material: Material): number | null => {
  const b = bindings.get(material);
  return b === undefined || b.state === 'detached' ? null : b.handle;
};
