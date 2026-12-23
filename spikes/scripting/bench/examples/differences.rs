//! Hand-run: where V8, QuickJS and Lumen answer the same expression differently. Prints only the
//! rows that differ. Add an expression as a row in `EXPRESSIONS`.

use rquickjs::{CatchResultExt, Context, Ctx, Function, Runtime, Value};

const EXPRESSIONS: &[&str] = &[
    // Numbers: a fixed-tick simulation replayed on another engine needs every bit equal.
    "bits(Math.sin)",
    "bits(Math.cos)",
    "bits(Math.tan)",
    "bits(Math.atan)",
    "bits(Math.exp)",
    "bits(Math.log)",
    "bits(Math.sqrt)",
    "bits(Math.cbrt)",
    "bits((x) => Math.atan2(x, 0.7))",
    "bits((x) => Math.pow(x, 1.7))",
    "bits((x) => Math.hypot(x, 0.3))",
    "(0.1 + 0.2).toString() + (1e21).toString() + (123.456).toFixed(1)",
    // Order
    "[5, 1, 4].sort().join() + Object.keys({ b: 1, 2: 1, a: 1, 1: 1 }).join()",
    // Messages and stacks
    "message(() => null.x)",
    "message(() => undefinedName)",
    "message(() => (1)())",
    "stack()",
    // Present or absent
    "typeof Intl",
    "typeof Temporal",
    "typeof WebAssembly",
    "typeof SharedArrayBuffer",
    "typeof WeakRef + typeof FinalizationRegistry",
    "typeof console + typeof setTimeout + typeof structuredClone",
    "typeof Iterator",
    "typeof Float16Array",
    "typeof Promise.try",
    "typeof Uint8Array.fromBase64",
    "parses('{ using a = null; }')",
    "parses('/(?<=a)b/v')",
    "parses('@(() => {}) class A {}')",
    // Locale
    "(1234.5).toLocaleString()",
    // Limits
    "depth() > 5000",
    "depth() > 10000",
];

const HELPERS: &str = r#"
function bits(f) {
  let hash = 0n;
  for (let i = 1; i < 20000; i++) {
    const [word] = new BigUint64Array(new Float64Array([f(i * 0.000137)]).buffer);
    hash = BigInt.asUintN(64, hash * 31n + word);
  }
  return hash.toString(16);
}
function message(f) { try { f(); return "no error"; } catch (e) { return e.name + ": " + e.message; } }
function stack() { return new Error("x").stack.split("\n").slice(0, 2).join(" | "); }
function parses(source) { try { new Function(source); return "yes"; } catch (e) { return "no"; } }
function depth() { let n = 0; const down = () => { n++; down(); }; try { down(); } catch {} return n; }
"#;

type Eval<'a> = Box<dyn FnMut(&str) -> String + 'a>;

fn main() {
    v8::V8::initialize_platform(v8::new_default_platform(0, false).make_shared());
    v8::V8::initialize();
    let mut isolate = v8::Isolate::new(Default::default());
    v8::scope!(let scope, &mut isolate);
    let context = v8::Context::new(scope, Default::default());
    let scope = &mut v8::ContextScope::new(scope, context);
    let quickjs = Context::full(&Runtime::new().unwrap()).unwrap();
    let mut lumen = lumen::Engine::new();

    let in_v8 = |source: &str| {
        v8::tc_scope!(let scope, scope);
        let code = v8::String::new(scope, source).unwrap();
        let value = v8::Script::compile(scope, code, None).and_then(|script| script.run(scope));
        let value = value
            .or_else(|| scope.exception())
            .expect("a value or an exception");
        value.to_rust_string_lossy(scope)
    };
    let in_quickjs = |source: &str| {
        quickjs.with(|ctx: Ctx| match ctx.eval::<Value, _>(source).catch(&ctx) {
            Ok(value) => {
                let string: Function = ctx.globals().get("String").unwrap();
                string.call((value,)).unwrap()
            }
            Err(error) => error.to_string(),
        })
    };
    let in_lumen = |source: &str| match lumen.eval(source, false) {
        Ok(lumen::Completion::Value(text)) => text,
        Ok(lumen::Completion::Throw { name, message }) => format!("{name}: {message}"),
        Err(error) => format!("SyntaxError: {}", error.message),
    };
    let mut engines: [(&str, Eval); 3] = [
        ("v8", Box::new(in_v8)),
        ("quickjs", Box::new(in_quickjs)),
        ("lumen", Box::new(in_lumen)),
    ];
    for (_, eval) in &mut engines {
        eval(HELPERS);
    }
    let mut same = 0;
    for expression in EXPRESSIONS {
        let answers = engines
            .each_mut()
            .map(|(name, eval)| (*name, eval(expression)));
        if answers.iter().all(|(_, answer)| *answer == answers[0].1) {
            same += 1;
            continue;
        }
        println!("{expression}");
        for (name, answer) in answers {
            println!("    {name:<8} {answer}");
        }
    }
    println!("{same} of {} expressions agree", EXPRESSIONS.len());
}
