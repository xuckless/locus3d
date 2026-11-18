// WASM surface of the naga GLSL->WGSL candidate: `preprocess` (pp-rs, flat token text) and `translate` (naga glsl-in + wgsl-out + reflection).
// Plain C ABI, no wasm-bindgen: alloc a buffer, write UTF-8 in, call, read the JSON result via result_ptr/result_len.
use naga::front::glsl::{Frontend, Options};
use naga::{ShaderStage, TypeInner};
use pp_rs::pp::Preprocessor;
use pp_rs::token::{Punct, TokenValue};
use serde_json::{json, Value};

static mut RESULT: Vec<u8> = Vec::new();

fn set_result(s: String) -> usize {
    #[allow(static_mut_refs)]
    unsafe {
        RESULT = s.into_bytes();
        RESULT.len()
    }
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}
#[no_mangle]
pub extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    unsafe { drop(Vec::from_raw_parts(ptr, 0, len)) }
}
#[no_mangle]
pub extern "C" fn result_ptr() -> *const u8 {
    #[allow(static_mut_refs)]
    unsafe {
        RESULT.as_ptr()
    }
}

fn input<'a>(ptr: *const u8, len: usize) -> &'a str {
    unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(ptr, len)) }
}

fn punct(p: Punct) -> &'static str {
    use Punct::*;
    match p {
        AddAssign => "+=", SubAssign => "-=", MulAssign => "*=", DivAssign => "/=", ModAssign => "%=",
        LeftShiftAssign => "<<=", RightShiftAssign => ">>=", AndAssign => "&=", XorAssign => "^=", OrAssign => "|=",
        Increment => "++", Decrement => "--", LogicalAnd => "&&", LogicalOr => "||", LogicalXor => "^^",
        LessEqual => "<=", GreaterEqual => ">=", EqualEqual => "==", NotEqual => "!=", LeftShift => "<<", RightShift => ">>",
        LeftBrace => "{", RightBrace => "}", LeftParen => "(", RightParen => ")", LeftBracket => "[", RightBracket => "]",
        LeftAngle => "<", RightAngle => ">", Semicolon => ";", Comma => ",", Colon => ":", Dot => ".", Equal => "=",
        Bang => "!", Minus => "-", Tilde => "~", Plus => "+", Star => "*", Slash => "/", Percent => "%", Pipe => "|",
        Caret => "^", Ampersand => "&", Question => "?",
    }
}

fn line_of(starts: &[usize], off: usize) -> u32 {
    (starts.partition_point(|&s| s <= off)) as u32
}

/// Runs the GLSL preprocessor. Result JSON: {ok, tokens:[[text,line]...]} (line = 1-based line in the input of the
/// token, or of the macro invocation for expanded tokens) or {ok:false, error, line}.
#[no_mangle]
pub extern "C" fn preprocess(ptr: *const u8, len: usize) -> usize {
    let src = input(ptr, len);
    let mut starts = vec![0usize];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    let mut pp = Preprocessor::new(src);
    let _ = pp.add_define("__VERSION__", "300");
    let _ = pp.add_define("GL_ES", "1");
    let mut toks: Vec<Value> = Vec::new();
    for item in pp {
        match item {
            Ok(t) => {
                let line = line_of(&starts, t.location.start as usize);
                let text = match t.value {
                    TokenValue::Ident(s) => s,
                    TokenValue::Integer(i) => format!("{}{}", i.value, if i.signed { "" } else { "u" }),
                    TokenValue::Float(f) => {
                        let s = format!("{:?}", f.value);
                        if s.contains(['.', 'e', 'E']) { s } else { format!("{s}.0") }
                    }
                    TokenValue::Punct(p) => punct(p).to_string(),
                    TokenValue::Version(v) => {
                        // Keep only the version number token and optional profile.
                        let mut s = String::from("#version");
                        for vt in v.tokens {
                            match vt.value {
                                TokenValue::Integer(i) => s += &format!(" {}", i.value),
                                TokenValue::Ident(p) => s += &format!(" {p}"),
                                _ => {}
                            }
                        }
                        s
                    }
                    TokenValue::Extension(_) | TokenValue::Pragma(_) => continue,
                };
                toks.push(json!([text, line]));
            }
            Err((e, loc)) => {
                let line = line_of(&starts, loc.start as usize);
                return set_result(json!({"ok": false, "error": format!("preprocessor: {e:?}"), "line": line}).to_string());
            }
        }
    }
    set_result(json!({"ok": true, "tokens": toks}).to_string())
}

fn ty_json(m: &naga::Module, h: naga::Handle<naga::Type>) -> Value {
    let t = &m.types[h];
    match &t.inner {
        TypeInner::Scalar(s) => json!({"t":"scalar","k":format!("{:?}",s.kind),"w":s.width}),
        TypeInner::Vector { size, scalar } => json!({"t":"vec","n":*size as u32,"k":format!("{:?}",scalar.kind),"w":scalar.width}),
        TypeInner::Matrix { columns, rows, scalar } => json!({"t":"mat","c":*columns as u32,"r":*rows as u32,"w":scalar.width}),
        TypeInner::Array { base, size, stride } => {
            let n = match size { naga::ArraySize::Constant(n) => n.get() as i64, _ => -1 };
            json!({"t":"array","n":n,"stride":stride,"of":ty_json(m,*base)})
        }
        TypeInner::Struct { members, span } => json!({
            "t":"struct","name":t.name,"size":span,
            "members": members.iter().map(|mem| json!({"name":mem.name,"offset":mem.offset,"ty":ty_json(m,mem.ty)})).collect::<Vec<_>>()
        }),
        TypeInner::Image { dim, arrayed, class } => json!({"t":"image","dim":format!("{dim:?}"),"arrayed":arrayed,"class":format!("{class:?}")}),
        TypeInner::Sampler { comparison } => json!({"t":"sampler","comparison":comparison}),
        other => json!({"t":format!("{other:?}")}),
    }
}

fn binding_json(b: &Option<naga::Binding>) -> Value {
    match b {
        Some(naga::Binding::Location { location, .. }) => json!(location),
        Some(naga::Binding::BuiltIn(bi)) => json!(format!("{bi:?}")),
        None => Value::Null,
    }
}

fn io_json(m: &naga::Module, ep: &naga::EntryPoint) -> Value {
    let mut ins = vec![];
    for a in &ep.function.arguments {
        match (&a.binding, &m.types[a.ty].inner) {
            (None, TypeInner::Struct { members, .. }) => {
                for mem in members {
                    ins.push(json!({"name":mem.name,"binding":binding_json(&mem.binding),"ty":ty_json(m,mem.ty)}));
                }
            }
            _ => ins.push(json!({"name":a.name,"binding":binding_json(&a.binding),"ty":ty_json(m,a.ty)})),
        }
    }
    let mut outs = vec![];
    if let Some(r) = &ep.function.result {
        match (&r.binding, &m.types[r.ty].inner) {
            (None, TypeInner::Struct { members, .. }) => {
                for mem in members {
                    outs.push(json!({"name":mem.name,"binding":binding_json(&mem.binding),"ty":ty_json(m,mem.ty)}));
                }
            }
            _ => outs.push(json!({"name":Value::Null,"binding":binding_json(&r.binding),"ty":ty_json(m,r.ty)})),
        }
    }
    json!({"inputs":ins,"outputs":outs})
}

fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        s += &format!(": {c}");
        cur = c.source();
    }
    s
}

/// Translates Vulkan-flavoured GLSL (as produced by the TS glue) to WGSL. stage: 0 vertex, 1 fragment.
/// Result JSON: {ok:true, wgsl, globals:[...], io:{inputs,outputs}} or {ok:false, errors:[{msg,line,col}]}.
#[no_mangle]
pub extern "C" fn translate(ptr: *const u8, len: usize, stage: u32) -> usize {
    let src = input(ptr, len);
    let st = if stage == 0 { ShaderStage::Vertex } else { ShaderStage::Fragment };
    let mut fe = Frontend::default();
    let mut module = match fe.parse(&Options::from(st), src) {
        Ok(m) => m,
        Err(pe) => {
            let errs: Vec<Value> = pe.errors.iter().map(|e| {
                let loc = e.meta.location(src);
                json!({"msg": e.kind.to_string(), "line": loc.line_number, "col": loc.line_position})
            }).collect();
            return set_result(json!({"ok": false, "stage": "parse", "errors": errs}).to_string());
        }
    };
    naga::compact::compact(&mut module, naga::compact::KeepUnused::No);
    let info = match naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module) {
        Ok(i) => i,
        Err(e) => {
            let (line, col) = e.spans().next().map(|(s, _)| { let l = s.location(src); (l.line_number, l.line_position) }).unwrap_or((0, 0));
            return set_result(json!({"ok": false, "stage": "validate", "errors": [{"msg": chain(e.as_inner()), "line": line, "col": col}]}).to_string());
        }
    };
    let wgsl = match naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty()) {
        Ok(w) => w,
        Err(e) => return set_result(json!({"ok": false, "stage": "wgsl-out", "errors": [{"msg": chain(&e), "line": 0, "col": 0}]}).to_string()),
    };
    let globals: Vec<Value> = module.global_variables.iter().map(|(_, g)| {
        let b = g.binding.as_ref().map(|b| json!({"group": b.group, "binding": b.binding}));
        json!({"name": g.name, "space": format!("{:?}", g.space), "binding": b, "ty": ty_json(&module, g.ty)})
    }).collect();
    let io = module.entry_points.first().map(|ep| io_json(&module, ep)).unwrap_or(Value::Null);
    set_result(json!({"ok": true, "wgsl": wgsl, "globals": globals, "io": io}).to_string())
}
