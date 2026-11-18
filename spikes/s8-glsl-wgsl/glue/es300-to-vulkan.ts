// Rewrites preprocessed GLSL ES 3.00 token streams into the Vulkan-flavoured GLSL 450 subset naga's frontend accepts,
// and records the binding plan the engine needs for reflection. Prototype for spike S8, not production code.
export type Tok = [text: string, line: number];
export type Stage = 'vertex' | 'fragment';

const PREC = new Set(['highp', 'mediump', 'lowp']);
const SAMPLER_TYPES: Record<string, { tex: string; smp: string }> = {
  sampler2D: { tex: 'texture2D', smp: 'sampler' },
  sampler3D: { tex: 'texture3D', smp: 'sampler' },
  samplerCube: { tex: 'textureCube', smp: 'sampler' },
  sampler2DArray: { tex: 'texture2DArray', smp: 'sampler' },
  sampler2DShadow: { tex: 'texture2D', smp: 'samplerShadow' },
  samplerCubeShadow: { tex: 'textureCube', smp: 'samplerShadow' },
  sampler2DArrayShadow: { tex: 'texture2DArray', smp: 'samplerShadow' },
  isampler2D: { tex: 'itexture2D', smp: 'sampler' },
  isampler3D: { tex: 'itexture3D', smp: 'sampler' },
  isamplerCube: { tex: 'itextureCube', smp: 'sampler' },
  isampler2DArray: { tex: 'itexture2DArray', smp: 'sampler' },
  usampler2D: { tex: 'utexture2D', smp: 'sampler' },
  usampler3D: { tex: 'utexture3D', smp: 'sampler' },
  usamplerCube: { tex: 'utextureCube', smp: 'sampler' },
  usampler2DArray: { tex: 'utexture2DArray', smp: 'sampler' },
};
/** Builtins that take the bare texture (no sampler) in Vulkan GLSL. */
const TEXTURE_ONLY_CALLS = new Set(['texelFetch', 'texelFetchOffset', 'textureSize', 'textureQueryLevels']);
/** Scalar/small element types whose uniform arrays need vec4 padding to satisfy WGSL's 16-byte uniform array stride. */
const PAD_ARRAY: Record<string, { to: string; swz: string }> = {
  float: { to: 'vec4', swz: '.x' }, int: { to: 'ivec4', swz: '.x' }, uint: { to: 'uvec4', swz: '.x' },
  vec2: { to: 'vec4', swz: '.xy' }, ivec2: { to: 'ivec4', swz: '.xy' }, uvec2: { to: 'uvec4', swz: '.xy' },
};

/** GLSL builtins naga's frontend does not know, defined as user functions when the shader mentions them. */
const POLYFILLS: Record<string, string> = {
  modf: 'float modf(float x, out float i) { i = trunc(x); return x - i; } vec2 modf(vec2 x, out vec2 i) { i = trunc(x); return x - i; } vec3 modf(vec3 x, out vec3 i) { i = trunc(x); return x - i; } vec4 modf(vec4 x, out vec4 i) { i = trunc(x); return x - i; }',
};

export interface UniformPlan { name: string; type: string; arrayLen: number | null; line: number; asInt?: boolean; padded?: { swz: string } }
export interface SamplerPlan { name: string; type: string; arrayLen: number | null; line: number }
export interface IoPlan { name: string; type: string; location: number }
export interface StageParse {
  stage: Stage;
  version: string | null;
  structs: Tok[][];
  uniforms: UniformPlan[];
  samplers: SamplerPlan[];
  userBlocks: Tok[][];
  ios: { dir: 'in' | 'out'; quals: string[]; type: string; name: string; arr: number | null; explicitLoc: number | null; line: number }[];
  rest: { toks: Tok[] }[];
  errors: { line: number; msg: string }[];
}

const isId = (s: string) => /^[A-Za-z_]\w*$/.test(s);

/** Splits the token stream into top-level items and classifies them. */
export function parseStage(stage: Stage, toks: Tok[]): StageParse {
  const P: StageParse = { stage, version: null, structs: [], uniforms: [], samplers: [], userBlocks: [], ios: [], rest: [], errors: [] };
  let i = 0;
  if (toks[0]?.[0].startsWith('#version')) { P.version = toks[0][0]; i = 1; }
  const items: Tok[][] = [];
  let cur: Tok[] = [], brace = 0, paren = 0, fnBody = false;
  for (; i < toks.length; i++) {
    const t = toks[i]; const s = t[0];
    cur.push(t);
    if (s === '(') paren++; else if (s === ')') paren--;
    else if (s === '{') { if (brace === 0) fnBody = toks[i - 1]?.[0] === ')'; brace++; }
    else if (s === '}') { brace--; if (brace === 0 && fnBody) { items.push(cur); cur = []; fnBody = false; } }
    else if (s === ';' && brace === 0 && paren === 0) { items.push(cur); cur = []; }
  }
  if (cur.length) items.push(cur);

  for (const it of items) {
    const txt = it.map((t) => t[0]);
    const line = it[0][1];
    if (txt[0] === 'precision') continue;
    if (txt[0] === 'invariant') continue;
    if (txt.includes('struct') && !txt.includes('uniform') && txt.indexOf('struct') <= 1) { P.structs.push(it); continue; }
    const ui = txt.indexOf('uniform');
    if (ui >= 0 && !txt.slice(0, ui).includes('(') || (ui >= 0 && txt[ui - 1] === ')')) {
      parseUniform(P, it, ui);
      continue;
    }
    let j = 0;
    if (txt[0] === 'layout') j = matchingIdx(txt, 1) + 1;
    const IO_Q = ['in', 'out', 'flat', 'smooth', 'centroid', 'noperspective', 'highp', 'mediump', 'lowp'];
    if (IO_Q.includes(txt[j]) && !txt.slice(j).includes('(') && txt.slice(j).some((x) => x === 'in' || x === 'out')) {
      parseIo(P, it, j);
      continue;
    }
    P.rest.push({ toks: it });
    void line;
  }
  return P;
}

function matchingIdx(txt: string[], open: number): number {
  let d = 0;
  for (let i = open; i < txt.length; i++) { if (txt[i] === '(') d++; else if (txt[i] === ')') { d--; if (d === 0) return i; } }
  return txt.length - 1;
}

function parseUniform(P: StageParse, it: Tok[], ui: number) {
  const line = it[0][1];
  const txt = it.map((t) => t[0]);
  // uniform block: `[layout(...)] uniform Name { ... } [inst];`
  if (txt.includes('{')) { P.userBlocks.push(it); return; }
  const body = txt.slice(ui + 1).filter((x) => !PREC.has(x));
  // split top-level commas after the type: "type a, b[2]"
  const type = body[0];
  let decls: string[][] = [[]];
  for (const x of body.slice(1)) { if (x === ',') decls.push([]); else if (x !== ';') decls[decls.length - 1].push(x); }
  for (const d of decls) {
    const name = d[0];
    let arr: number | null = null;
    if (d[1] === '[') {
      const n = Number(d[2].replace(/u$/, ''));
      if (!Number.isFinite(n) || d[3] !== ']') { P.errors.push({ line, msg: `array size of uniform '${name}' is not a literal after preprocessing` }); continue; }
      arr = n;
    }
    if (arr === 0) continue; // three emits zero-length arrays when a feature is off; GLSL ES forbids them, WebGL drivers tolerate it
    if (SAMPLER_TYPES[type]) P.samplers.push({ name, type, arrayLen: arr, line });
    else P.uniforms.push({ name, type, arrayLen: arr, line });
  }
}

function parseIo(P: StageParse, it: Tok[], dirIdx: number) {
  const txt = it.map((t) => t[0]);
  let explicitLoc: number | null = null;
  const li = txt.indexOf('layout');
  if (li >= 0) {
    const m = txt.slice(li).join(' ').match(/location\s*=\s*(\d+)/);
    if (m) explicitLoc = Number(m[1]);
  }
  const noLayout = li >= 0 ? txt.slice(txt.indexOf(')', li) + 1) : txt;
  const dir = noLayout.includes('in') && !noLayout.includes('out') ? 'in' : 'out';
  const rest = noLayout.filter((x) => x !== 'in' && x !== 'out' && x !== ';' && !PREC.has(x));
  const quals = rest.filter((x) => ['flat', 'smooth', 'centroid', 'noperspective'].includes(x));
  const r2 = rest.filter((x) => !quals.includes(x));
  const type = r2[0]; const name = r2[1];
  const arr = r2[2] === '[' ? Number(r2[3]) : null;
  P.ios.push({ dir, quals, type, name, arr, explicitLoc, line: it[0][1] });
  void dirIdx;
}

// ---------------------------------------------------------------------------------------------------------------
// Emission

export interface Plan {
  uniforms: UniformPlan[]; // union over both stages, block order
  samplers: { name: string; type: string; textureBinding: number; samplerBinding: number; group: number; line: number }[];
  structs: Map<string, Tok[]>;
  varyings: Map<string, number>;
  vsOutputs: Set<string>;
  userBlockBindings: Map<string, number>;
}

class Out {
  lines: { text: string; orig: number }[] = [];
  private cur: string[] = [];
  private curLine = -1;
  push(text: string, orig: number) {
    if (orig !== this.curLine && this.cur.length) this.flush();
    this.curLine = orig;
    this.cur.push(text);
  }
  flush() { if (this.cur.length) this.lines.push({ text: this.cur.join(' '), orig: this.curLine }); this.cur = []; }
  raw(text: string, orig: number) { this.flush(); this.lines.push({ text, orig }); }
  end() { this.flush(); }
}

function structName(it: Tok[]): string { return it[it.findIndex((t) => t[0] === 'struct') + 1][0]; }

/** Rewrites one stage into Vulkan GLSL 450; returns the text and an output-line -> original-line map. */
export function emitStage(P: StageParse, plan: Plan, attrLoc: Record<string, number>): { text: string; lineMap: number[]; used: Set<string>; errors: StageParse['errors'] } {
  const o = new Out();
  const errors = [...P.errors];
  const used = new Set<string>();
  o.raw('#version 450 core', 1);
  for (const s of plan.structs.values()) for (const t of s) o.push(t[0], t[1]);
  o.end();
  // Uniform block (union over stages): same layout in both stages so one buffer serves both.
  if (plan.uniforms.length) {
    o.raw('layout(set = 0, binding = 0) uniform Uniforms {', 1);
    for (const u of plan.uniforms) {
      const pad = u.padded ? PAD_ARRAY[u.type] : null;
      const ty = u.asInt ? 'int' : pad ? pad.to : u.type;
      o.raw(`  ${ty} ${u.name}${u.arrayLen != null ? `[${u.arrayLen}]` : ''};`, u.line);
    }
    o.raw('};', 1);
  }
  for (const s of plan.samplers) {
    const base = s.type;
    const spec = SAMPLER_TYPES[base];
    o.raw(`layout(set = ${s.group}, binding = ${s.textureBinding}) uniform ${spec.tex} ${s.name}_tex;`, s.line);
    o.raw(`layout(set = ${s.group}, binding = ${s.samplerBinding}) uniform ${spec.smp} ${s.name}_smp;`, s.line);
  }
  for (const b of P.userBlocks) {
    const txt = b.map((t) => t[0]);
    const nm = txt[txt.indexOf('{') - 1];
    const k = plan.userBlockBindings.get(nm)!;
    const start = txt.indexOf('uniform');
    o.raw(`layout(std140, set = 2, binding = ${k})`, b[0][1]);
    for (const t of b.slice(start)) if (!PREC.has(t[0])) o.push(t[0], t[1]);
    o.end();
  }
  let outCounter = 0, inCounter = 0;
  const matAttrs = new Map<string, string>();
  for (const io of P.ios) {
    // GLSL links a fragment input the vertex stage never writes (value undefined); WebGPU rejects the pipeline. Make it a zero-initialised global.
    if (P.stage === 'fragment' && io.dir === 'in' && !plan.vsOutputs.has(io.name)) {
      o.raw(`${io.type} ${io.name}${io.arr != null ? `[${io.arr}]` : ''};`, io.line);
      continue;
    }
    let loc = io.explicitLoc;
    if (loc == null) {
      if (P.stage === 'vertex' && io.dir === 'in') loc = attrLoc[io.name] ?? inCounter++;
      else if (P.stage === 'fragment' && io.dir === 'out') loc = outCounter++;
      else loc = plan.varyings.get(io.name) ?? -1;
    }
    // WGSL cannot take a matrix as a vertex input: split `in mat4 m` into column vec4 attributes at consecutive locations.
    const mm = P.stage === 'vertex' && io.dir === 'in' ? io.type.match(/^mat(\d)(?:x(\d))?$/) : null;
    if (mm) {
      const cols = Number(mm[1]), rows = Number(mm[2] ?? mm[1]);
      for (let c = 0; c < cols; c++) o.raw(`layout(location = ${loc + c}) in vec${rows} ${io.name}_c${c};`, io.line);
      if (io.explicitLoc == null) { if (attrLoc[io.name] == null) inCounter += cols - 1; }
      matAttrs.set(io.name, `${io.type}(${Array.from({ length: cols }, (_, c) => `${io.name}_c${c}`).join(', ')})`);
      continue;
    }
    o.raw(`layout(location = ${loc}) ${io.quals.join(' ')} ${io.dir} ${io.type} ${io.name}${io.arr != null ? `[${io.arr}]` : ''};`, io.line);
  }

  const mentioned = new Set(P.rest.flatMap((r) => r.toks.map((t) => t[0])));
  for (const [name, src] of Object.entries(POLYFILLS)) if (mentioned.has(name)) o.raw(src, 1);
  // Function table: which user functions take sampler params
  const samplerFns = new Set<string>();
  for (const r of P.rest) {
    const t = r.toks.map((x) => x[0]);
    const p = t.indexOf('(');
    if (p > 0 && isId(t[p - 1])) {
      const end = matching(t, p);
      if (t.slice(p, end).some((x) => SAMPLER_TYPES[x])) samplerFns.add(t[p - 1]);
    }
  }
  const globalSamplers = new Map(plan.samplers.map((s) => [s.name, s]));
  const planSamplerNames = new Set(P.samplers.map((s) => s.name));
  const uMap = new Map(plan.uniforms.map((u) => [u.name, u]));

  for (const r of P.rest) {
    const t = r.toks;
    const txt = t.map((x) => x[0]);
    // Function header: expand sampler params, remember them as local samplers.
    const localSamplers = new Map<string, string>();
    let hdrEnd = -1;
    const lp = txt.indexOf('(');
    if (lp > 0 && isId(txt[lp - 1]) && !['if', 'for', 'while', 'switch'].includes(txt[lp - 1]) && txt.indexOf('=') === -1 || (lp > 0 && txt.indexOf('{') > lp && txt.indexOf('=') > txt.indexOf('{'))) {
      if (lp > 0 && isId(txt[lp - 1])) hdrEnd = matching(txt, lp);
    }
    const stack: (string | null)[] = [];
    const prev = (k: number) => txt[k - 1];
    for (let k = 0; k < t.length; k++) {
      const [s, ln] = t[k];
      if (PREC.has(s)) continue;
      if (s === 'gl_PointSize') { while (k < t.length && txt[k] !== ';') k++; continue; } // WGSL has no point size; points are 1px
      if (s === 'const' && hdrEnd >= 0 && k > lp && k < hdrEnd) continue; // naga rejects `const in T p`
      // parameter list sampler expansion
      if (hdrEnd >= 0 && k > lp && k < hdrEnd && SAMPLER_TYPES[s]) {
        const name = txt[k + 1];
        const spec = SAMPLER_TYPES[s];
        localSamplers.set(name, s);
        o.push(`${spec.tex} ${name}_tex , ${spec.smp} ${name}_smp`, ln);
        k++;
        continue;
      }
      if (s === '(') { stack.push(isId(prev(k) ?? '') ? prev(k) : null); o.push(s, ln); continue; }
      if (s === ')') { stack.pop(); o.push(s, ln); continue; }
      if (s === 'gl_VertexID') { o.push('gl_VertexIndex', ln); continue; }
      if (s === 'gl_InstanceID') { o.push('gl_InstanceIndex', ln); continue; }
      if (matAttrs.has(s) && prev(k) !== '.') { used.add(s); o.push(matAttrs.get(s)!, ln); continue; }
      if (isId(s) && prev(k) !== '.') {
        let sname = s, type: string | undefined;
        if (localSamplers.has(s)) type = localSamplers.get(s);
        else if (globalSamplers.has(s) && planSamplerNames.has(s)) type = globalSamplers.get(s)!.type;
        else if (txt[k + 1] === '[' && globalSamplers.has(`${s}_${txt[k + 2]}`) && planSamplerNames.has(s)) {
          sname = `${s}_${txt[k + 2]}`; type = globalSamplers.get(sname)!.type; used.add(s); k += 3;
        }
        if (type) {
          used.add(s);
          const callee = stack[stack.length - 1];
          const base = sname;
          if (callee && samplerFns.has(callee)) o.push(`${base}_tex , ${base}_smp`, ln);
          else if (callee && TEXTURE_ONLY_CALLS.has(callee)) o.push(`${base}_tex`, ln);
          else o.push(`${type}(${base}_tex, ${base}_smp)`, ln);
          continue;
        }
        const u = uMap.get(s);
        if (u && !localSamplers.has(s) && !(hdrEnd >= 0 && k < hdrEnd) && P.uniforms.some((q) => q.name === s)) {
          used.add(s);
          if (u.asInt) { o.push(`(${s} != 0)`, ln); continue; }
          if (u.padded && txt[k + 1] === '[') {
            const end = matching(txt, k + 1);
            o.push(s, ln);
            for (let j = k + 1; j <= end; j++) o.push(t[j][0], t[j][1]);
            o.push(PAD_ARRAY[u.type].swz, ln);
            k = end; continue;
          }
        }
      }
      o.push(s, ln);
    }
    o.end();
  }
  o.end();
  return { text: o.lines.map((l) => l.text).join('\n') + '\n', lineMap: [0, ...o.lines.map((l) => l.orig)], used, errors };
}

function matching(txt: string[], open: number): number {
  const o = txt[open], c = o === '(' ? ')' : o === '[' ? ']' : '}';
  let d = 0;
  for (let i = open; i < txt.length; i++) { if (txt[i] === o) d++; else if (txt[i] === c) { d--; if (d === 0) return i; } }
  return txt.length - 1;
}

/** Builds the cross-stage plan: union of uniforms, samplers (with bindings), structs, varying locations. */
export function buildPlan(vs: StageParse, fs: StageParse): { plan: Plan; errors: string[] } {
  const errors: string[] = [];
  const plan: Plan = { uniforms: [], samplers: [], structs: new Map(), varyings: new Map(), vsOutputs: new Set(), userBlockBindings: new Map() };
  for (const P of [vs, fs]) for (const s of P.structs) { const n = structName(s); if (!plan.structs.has(n)) plan.structs.set(n, s); }
  for (const P of [vs, fs]) {
    for (const u of P.uniforms) {
      const ex = plan.uniforms.find((q) => q.name === u.name);
      if (ex) { if (ex.type !== u.type || ex.arrayLen !== u.arrayLen) errors.push(`uniform '${u.name}' declared with different types in vertex and fragment stages (line ${u.line})`); continue; }
      const q: UniformPlan = { ...u };
      if (u.type === 'bool' && u.arrayLen == null) { q.asInt = true; }
      else if (u.arrayLen != null && PAD_ARRAY[u.type]) q.padded = { swz: PAD_ARRAY[u.type].swz };
      plan.uniforms.push(q);
    }
    for (const s of P.samplers) {
      const names = s.arrayLen != null ? Array.from({ length: s.arrayLen }, (_, k) => `${s.name}_${k}`) : [s.name];
      for (const n of names) {
        if (plan.samplers.find((q) => q.name === n)) continue;
        const i = plan.samplers.length;
        plan.samplers.push({ name: n, type: s.type, textureBinding: 2 * i, samplerBinding: 2 * i + 1, group: 1, line: s.line });
      }
    }
    for (const b of P.userBlocks) {
      const txt = b.map((t) => t[0]); const nm = txt[txt.indexOf('{') - 1];
      if (!plan.userBlockBindings.has(nm)) plan.userBlockBindings.set(nm, plan.userBlockBindings.size);
    }
  }
  for (const io of vs.ios) if (io.dir === 'out') plan.vsOutputs.add(io.name);
  for (const io of vs.ios) if (io.dir === 'out') plan.varyings.set(io.name, io.explicitLoc ?? plan.varyings.size);
  for (const io of fs.ios) if (io.dir === 'in' && !plan.varyings.has(io.name)) plan.varyings.set(io.name, io.explicitLoc ?? plan.varyings.size);
  return { plan, errors };
}
