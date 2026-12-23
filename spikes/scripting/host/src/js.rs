//! Runs JavaScript on V8. Values cross in the shapes `jco guest-types` declares for the WIT, so
//! the generated `.d.ts` is the truth for scripts.

use crate::{
    build::fail,
    ecs::{
        EcsHost,
        wit::{
            self,
            ecs::{EcsError, Host as _},
            logging::{Host as _, Level},
        },
    },
    plugin::Program,
    report::{At, ScriptError, Stage},
    watchdog::{BUDGET, Watchdog},
};
use bevy::prelude::World;
use std::{cell::RefCell, path::Path, rc::Rc, sync::Once, time::Instant};
use v8::{Global, Local, PinScope};

/// Why a native function gave no value.
enum Thrown<'s> {
    New(Local<'s, v8::Value>),
    /// A script getter threw, and V8 already holds the exception.
    Pending,
}
type Js<'s, T> = Result<T, Thrown<'s>>;
type Args<'s> = v8::FunctionCallbackArguments<'s>;
type Native = for<'s, 'i> fn(&mut PinScope<'s, 'i>, &Args<'s>) -> Js<'s, Local<'s, v8::Value>>;

const ECS: &str = "locus:script/ecs@0.1.0";
const LOGGING: &str = "locus:script/logging@0.1.0";

/// Every WIT import: its interface, which is also the module scripts import, and its JavaScript
/// name. A new WIT function needs a row here; `every_wit_function_has_a_js_binding` fails without.
const IMPORTS: &[(&str, &str, Native)] = &[
    (ECS, "query", query),
    (ECS, "getTransform", get_transform),
    (ECS, "setTransform", set_transform),
    (ECS, "readTransforms", read_transforms),
    (ECS, "writeTransforms", write_transforms),
    (ECS, "spawn", spawn),
    (ECS, "despawn", despawn),
    (LOGGING, "log", log),
];

/// One isolate for all scripts, one context for each. V8 wants isolates dropped in reverse order of
/// creation, which hot reload could not promise if each script had its own.
pub struct JsEngine {
    isolate: v8::OwnedIsolate,
    watchdog: Watchdog,
}
pub type SharedJs = Rc<RefCell<JsEngine>>;

/// What one call into a script leaves behind besides its result. Lives in the isolate.
struct Call {
    started: Instant,
    context: Global<v8::Context>,
    rejected: Option<Global<v8::Value>>,
    /// Where the watchdog found the script when it ended it.
    stuck: Option<At>,
}

impl JsEngine {
    pub fn shared() -> SharedJs {
        static START: Once = Once::new();
        START.call_once(|| {
            // "Unprotected": otherwise only threads started by this one may run V8 on CPUs with
            // memory protection keys.
            let platform = v8::new_unprotected_default_platform(0, false).make_shared();
            v8::V8::initialize_platform(platform);
            v8::V8::initialize();
        });
        let mut isolate = v8::Isolate::new(v8::CreateParams::default());
        isolate.set_slot(EcsHost::new());
        isolate.set_promise_reject_callback(on_reject);
        let handle = isolate.thread_safe_handle();
        let watchdog = Watchdog::new(move || {
            handle.request_interrupt(on_timeout, std::ptr::null_mut());
        });
        Rc::new(RefCell::new(Self { isolate, watchdog }))
    }

    /// Runs `action` in `context` and turns whatever went wrong into a `ScriptError`.
    fn run<T>(
        &mut self,
        path: &Path,
        stage: Stage,
        context: &Global<v8::Context>,
        action: impl for<'s, 'i> FnOnce(&mut PinScope<'s, 'i>) -> Option<T>,
    ) -> Result<T, ScriptError> {
        let Self { isolate, watchdog } = self;
        isolate.set_slot(Call {
            started: Instant::now(),
            context: context.clone(),
            rejected: None,
            stuck: None,
        });
        let result = {
            v8::scope_with_context!(let scope, isolate, context);
            v8::tc_scope!(let scope, scope);
            let result = watchdog.watch(|| action(scope));
            let call = scope.remove_slot::<Call>().expect("set above");
            let rejected = call.rejected.map(|value| Local::new(scope, value));
            match (call.stuck, scope.exception().or(rejected), result) {
                (Some(at), ..) => Err(fail(
                    path,
                    stage,
                    at,
                    format!("ran for more than {BUDGET:?}"),
                )),
                (_, Some(thrown), _) => {
                    let message = scope.message();
                    let message =
                        message.unwrap_or_else(|| v8::Exception::create_message(scope, thrown));
                    let text = thrown.to_rust_string_lossy(scope);
                    Err(fail(path, stage, place(scope, path, message), text))
                }
                (_, _, Some(value)) => Ok(value),
                (_, _, None) => Err(fail(
                    path,
                    stage,
                    At::Unknown,
                    "the script does not export tick(dt)",
                )),
            }
        };
        let platform = v8::V8::get_current_platform();
        while v8::Platform::pump_message_loop(&platform, isolate, false) {}
        result
    }

    fn host(&mut self) -> &mut EcsHost {
        self.isolate.get_slot_mut().expect("set at creation")
    }
}

fn place(scope: &PinScope, path: &Path, message: Local<v8::Message>) -> At {
    let file = message
        .get_script_resource_name(scope)
        .map(|name| name.to_rust_string_lossy(scope));
    match message.get_line_number(scope) {
        Some(line) if file.as_deref() == path.to_str() => At::Line {
            line: line as u32,
            column: Some(message.get_start_column() as u32 + 1),
        },
        _ => At::Unknown,
    }
}

/// Runs on the script's own thread, inside whatever loop it is in.
unsafe extern "C" fn on_timeout(mut isolate: v8::UnsafeRawIsolatePtr, _: *mut std::ffi::c_void) {
    let isolate = unsafe { v8::Isolate::ref_from_raw_isolate_ptr_mut(&mut isolate) };
    v8::scope!(let scope, isolate);
    let context = match scope.get_slot::<Call>() {
        Some(call) if call.started.elapsed() >= BUDGET => call.context.clone(),
        // The request came late: that script is done, and another call may be running.
        _ => return,
    };
    let context = Local::new(scope, context);
    let scope = &mut v8::ContextScope::new(scope, context);
    let frame =
        v8::StackTrace::current_stack_trace(scope, 1).and_then(|trace| trace.get_frame(scope, 0));
    let at = frame.map_or(At::Unknown, |frame| At::Line {
        line: frame.get_line_number() as u32,
        column: Some(frame.get_column() as u32),
    });
    scope.get_slot_mut::<Call>().expect("matched above").stuck = Some(at);
    scope.terminate_execution();
}

unsafe extern "C" fn on_reject(message: v8::PromiseRejectMessage) {
    v8::callback_scope!(unsafe scope, &message);
    let rejected = match message.get_event() {
        v8::PromiseRejectEvent::PromiseRejectWithNoHandler => {
            message.get_value().map(|value| Global::new(scope, value))
        }
        v8::PromiseRejectEvent::PromiseHandlerAddedAfterReject => None,
        _ => return,
    };
    if let Some(call) = scope.get_slot_mut::<Call>() {
        call.rejected = rejected;
    }
}

pub struct JsProgram {
    engine: SharedJs,
    context: Global<v8::Context>,
    tick: Global<v8::Function>,
}

impl JsProgram {
    pub fn start(path: &Path, source: &str, engine: &SharedJs) -> Result<Self, ScriptError> {
        let mut js = engine.borrow_mut();
        let context = {
            v8::scope!(let scope, &mut js.isolate);
            let context = v8::Context::new(scope, Default::default());
            let scope = &mut v8::ContextScope::new(scope, context);
            let functions = v8::Array::new(scope, IMPORTS.len() as i32);
            for index in 0..IMPORTS.len() as u32 {
                let data = v8::Integer::new_from_unsigned(scope, index).into();
                let function = v8::Function::builder(dispatch)
                    .data(data)
                    .build(scope)
                    .unwrap();
                functions.set_index(scope, index, function.into());
            }
            let key = string(scope, "__locus").into();
            context.global(scope).set(scope, key, functions.into());
            Global::new(scope, context)
        };
        let tick = js.run(path, Stage::Load, &context, |scope| {
            let module = compile(scope, &path.to_string_lossy(), source)?;
            module.instantiate_module(scope, resolve)?;
            module.evaluate(scope)?;
            let exports = module.get_module_namespace().to_object(scope)?;
            let key = string(scope, "tick").into();
            let tick: Local<v8::Function> = exports.get(scope, key)?.try_into().ok()?;
            Some(Global::new(scope, tick))
        })?;
        Ok(Self {
            engine: engine.clone(),
            context,
            tick,
        })
    }
}

impl Program for JsProgram {
    fn tick(&mut self, path: &Path, world: &mut World, dt: f32) -> Result<(), ScriptError> {
        let mut js = self.engine.borrow_mut();
        js.host().enter(path, world);
        let result = js.run(path, Stage::Tick, &self.context, |scope| {
            let dt = v8::Number::new(scope, dt.into()).into();
            let this = v8::undefined(scope).into();
            Local::new(scope, &self.tick)
                .call(scope, this, &[dt])
                .map(|_| ())
        });
        js.host().leave(world);
        result
    }
}

fn compile<'s>(
    scope: &PinScope<'s, '_>,
    name: &str,
    source: &str,
) -> Option<Local<'s, v8::Module>> {
    let name = string(scope, name).into();
    let origin = v8::ScriptOrigin::new(scope, name, 0, 0, false, 0, None, false, false, true, None);
    let source = string(scope, source);
    let mut source = v8::script_compiler::Source::new(source, Some(&origin));
    v8::script_compiler::compile_module(scope, &mut source)
}

/// An imported WIT interface becomes a module that re-exports its rows of `IMPORTS`.
fn resolve<'s>(
    context: Local<'s, v8::Context>,
    specifier: Local<'s, v8::String>,
    _: Local<'s, v8::FixedArray>,
    _: Local<'s, v8::Module>,
) -> Option<Local<'s, v8::Module>> {
    v8::callback_scope!(unsafe scope, context);
    let wanted = specifier.to_rust_string_lossy(scope);
    let rows = IMPORTS
        .iter()
        .enumerate()
        .filter(|(_, (module, ..))| *module == wanted);
    let source: String = rows
        .map(|(index, (_, name, _))| format!("export const {name} = globalThis.__locus[{index}];"))
        .collect();
    if source.is_empty() {
        let thrown = error(scope, &format!("there is no module '{wanted}'"));
        scope.throw_exception(thrown);
        return None;
    }
    compile(scope, &wanted, &source)
}

/// The one function V8 calls; its data is the row in `IMPORTS`.
fn dispatch<'s>(
    scope: &mut PinScope<'s, '_>,
    args: Args<'s>,
    mut result: v8::ReturnValue<'s, v8::Value>,
) {
    let row = args
        .data()
        .uint32_value(scope)
        .expect("set by JsProgram::start");
    match IMPORTS[row as usize].2(scope, &args) {
        Ok(value) => result.set(value),
        Err(Thrown::New(value)) => {
            scope.throw_exception(value);
        }
        Err(Thrown::Pending) => {}
    }
}

fn string<'s>(scope: &PinScope<'s, '_>, text: &str) -> Local<'s, v8::String> {
    v8::String::new_from_utf8(scope, text.as_bytes(), v8::NewStringType::Internalized)
        .expect("shorter than V8's limit of 512 MiB")
}

fn error<'s>(scope: &PinScope<'s, '_>, text: &str) -> Local<'s, v8::Value> {
    let text = string(scope, text);
    v8::Exception::error(scope, text)
}

fn type_error<'s>(scope: &PinScope<'s, '_>, text: &str) -> Thrown<'s> {
    let text = string(scope, text);
    Thrown::New(v8::Exception::type_error(scope, text))
}

/// Calls the ECS. A WIT `result` error is thrown as `Error & { payload }`; a trap as an `Error`.
fn ask<'s, T>(
    scope: &mut PinScope<'s, '_>,
    call: impl FnOnce(&mut EcsHost) -> wasmtime::Result<Result<T, EcsError>>,
) -> Js<'s, T> {
    match call(scope.get_slot_mut().expect("set at creation")) {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(name)) => {
            let thrown = error(scope, name.name());
            let (key, payload) = (string(scope, "payload"), string(scope, name.name()));
            let object: Local<v8::Object> = thrown.try_into().expect("an Error is an object");
            object.set(scope, key.into(), payload.into());
            Err(Thrown::New(thrown))
        }
        Err(trap) => Err(Thrown::New(error(scope, &trap.to_string()))),
    }
}

fn undefined<'s>(scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
    v8::undefined(scope).into()
}

fn entity<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, u64> {
    let bits = Local::<v8::BigInt>::try_from(value).map(|bits| bits.u64_value().0);
    bits.map_err(|_| type_error(scope, "an entity is a bigint"))
}

fn strings<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Vec<String>> {
    let list = Local::<v8::Array>::try_from(value)
        .map_err(|_| type_error(scope, "expected an array of strings"))?;
    (0..list.length())
        .map(|i| {
            let item = list.get_index(scope, i).ok_or(Thrown::Pending)?;
            Ok(item
                .to_string(scope)
                .ok_or(Thrown::Pending)?
                .to_rust_string_lossy(scope))
        })
        .collect()
}

fn elements<'s, A, T: bytemuck::Pod>(
    scope: &PinScope<'s, '_>,
    value: Local<'s, v8::Value>,
    name: &str,
) -> Js<'s, Vec<T>>
where
    Local<'s, A>: TryFrom<Local<'s, v8::Value>>,
{
    if Local::<A>::try_from(value).is_err() {
        return Err(type_error(scope, &format!("expected a {name}")));
    }
    let view: Local<v8::ArrayBufferView> = value.try_into().expect("a typed array is a view");
    let mut items = vec![T::zeroed(); view.byte_length() / size_of::<T>()];
    view.copy_contents(bytemuck::cast_slice_mut(&mut items));
    Ok(items)
}

/// Hands a Rust buffer to V8 without copying it.
fn buffer<'s, T: bytemuck::Pod>(
    scope: &PinScope<'s, '_>,
    items: Vec<T>,
) -> Local<'s, v8::ArrayBuffer> {
    struct Owned<T>(Vec<T>);
    impl<T: bytemuck::Pod> AsMut<[u8]> for Owned<T> {
        fn as_mut(&mut self) -> &mut [u8] {
            bytemuck::cast_slice_mut(&mut self.0)
        }
    }
    let store = v8::ArrayBuffer::new_backing_store_from_bytes(Box::new(Owned(items)));
    v8::ArrayBuffer::with_backing_store(scope, &store.make_shared())
}

fn object<'s, const N: usize>(
    scope: &PinScope<'s, '_>,
    fields: [(&str, Local<'s, v8::Value>); N],
) -> Local<'s, v8::Value> {
    let object = v8::Object::new(scope);
    for (name, value) in fields {
        object.set(scope, string(scope, name).into(), value);
    }
    object.into()
}

fn floats<'s, const N: usize>(
    scope: &PinScope<'s, '_>,
    names: [&str; N],
    values: [f32; N],
) -> Local<'s, v8::Value> {
    let mut values = values.into_iter();
    object(
        scope,
        names.map(|name| {
            let value = values.next().expect("as many values as names");
            (name, v8::Number::new(scope, value.into()).into())
        }),
    )
}

fn numbers<'s, const N: usize>(
    scope: &PinScope<'s, '_>,
    parent: Local<'s, v8::Value>,
    field: &str,
    names: [&str; N],
) -> Js<'s, [f32; N]> {
    let get = |object: Local<'s, v8::Value>, name: &str| match Local::<v8::Object>::try_from(object)
    {
        Ok(object) => object
            .get(scope, string(scope, name).into())
            .ok_or(Thrown::Pending),
        Err(_) => Err(type_error(
            scope,
            &format!("cannot read '{name}': not an object"),
        )),
    };
    let object = get(parent, field)?;
    let mut numbers = [0.0; N];
    for (number, name) in numbers.iter_mut().zip(names) {
        *number = get(object, name)?
            .number_value(scope)
            .ok_or(Thrown::Pending)? as f32;
    }
    Ok(numbers)
}

const XYZ: [&str; 3] = ["x", "y", "z"];
const XYZW: [&str; 4] = ["x", "y", "z", "w"];

fn transform<'s>(
    scope: &PinScope<'s, '_>,
    value: Local<'s, v8::Value>,
) -> Js<'s, wit::ecs::Transform> {
    let vec3 = |[x, y, z]: [f32; 3]| wit::ecs::Vec3 { x, y, z };
    let translation = vec3(numbers(scope, value, "translation", XYZ)?);
    let [x, y, z, w] = numbers(scope, value, "rotation", XYZW)?;
    let scale = vec3(numbers(scope, value, "scale", XYZ)?);
    Ok(wit::ecs::Transform {
        translation,
        rotation: wit::ecs::Quat { x, y, z, w },
        scale,
    })
}

fn query<'s>(scope: &mut PinScope<'s, '_>, args: &Args<'s>) -> Js<'s, Local<'s, v8::Value>> {
    let names = strings(scope, args.get(0))?;
    let found = ask(scope, |ecs| ecs.query(names))?;
    let length = found.len();
    let buffer = buffer(scope, found);
    Ok(v8::BigUint64Array::new(scope, buffer, 0, length)
        .expect("fits its buffer")
        .into())
}

fn get_transform<'s>(
    scope: &mut PinScope<'s, '_>,
    args: &Args<'s>,
) -> Js<'s, Local<'s, v8::Value>> {
    let entity = entity(scope, args.get(0))?;
    let t = ask(scope, |ecs| ecs.get_transform(entity))?;
    let (p, r, s) = (t.translation, t.rotation, t.scale);
    let fields = [
        ("translation", floats(scope, XYZ, [p.x, p.y, p.z])),
        ("rotation", floats(scope, XYZW, [r.x, r.y, r.z, r.w])),
        ("scale", floats(scope, XYZ, [s.x, s.y, s.z])),
    ];
    Ok(object(scope, fields))
}

fn set_transform<'s>(
    scope: &mut PinScope<'s, '_>,
    args: &Args<'s>,
) -> Js<'s, Local<'s, v8::Value>> {
    let entity = entity(scope, args.get(0))?;
    let value = transform(scope, args.get(1))?;
    ask(scope, |ecs| ecs.set_transform(entity, value))?;
    Ok(undefined(scope))
}

fn read_transforms<'s>(
    scope: &mut PinScope<'s, '_>,
    args: &Args<'s>,
) -> Js<'s, Local<'s, v8::Value>> {
    let entities = elements::<v8::BigUint64Array, _>(scope, args.get(0), "BigUint64Array")?;
    let floats = ask(scope, |ecs| ecs.read_transforms(entities))?;
    let length = floats.len();
    let buffer = buffer(scope, floats);
    Ok(v8::Float32Array::new(scope, buffer, 0, length)
        .expect("fits its buffer")
        .into())
}

fn write_transforms<'s>(
    scope: &mut PinScope<'s, '_>,
    args: &Args<'s>,
) -> Js<'s, Local<'s, v8::Value>> {
    let entities = elements::<v8::BigUint64Array, _>(scope, args.get(0), "BigUint64Array")?;
    let values = elements::<v8::Float32Array, _>(scope, args.get(1), "Float32Array")?;
    ask(scope, |ecs| ecs.write_transforms(entities, values))?;
    Ok(undefined(scope))
}

fn spawn<'s>(scope: &mut PinScope<'s, '_>, args: &Args<'s>) -> Js<'s, Local<'s, v8::Value>> {
    let names = strings(scope, args.get(0))?;
    let at = transform(scope, args.get(1))?;
    let entity = ask(scope, |ecs| ecs.spawn(names, at))?;
    Ok(v8::BigInt::new_from_u64(scope, entity).into())
}

fn despawn<'s>(scope: &mut PinScope<'s, '_>, args: &Args<'s>) -> Js<'s, Local<'s, v8::Value>> {
    let entity = entity(scope, args.get(0))?;
    ask(scope, |ecs| ecs.despawn(entity))?;
    Ok(undefined(scope))
}

fn log<'s>(scope: &mut PinScope<'s, '_>, args: &Args<'s>) -> Js<'s, Local<'s, v8::Value>> {
    let level = match &*args.get(0).to_rust_string_lossy(scope) {
        "info" => Level::Info,
        "warn" => Level::Warn,
        "error" => Level::Error,
        other => return Err(type_error(scope, &format!("unknown log level {other}"))),
    };
    let message = args.get(1).to_rust_string_lossy(scope);
    ask(scope, |ecs| ecs.log(level, message).map(Ok))?;
    Ok(undefined(scope))
}

#[cfg(test)]
mod tests {
    use super::IMPORTS;
    use std::collections::BTreeSet;
    use wit_parser::Resolve;

    #[test]
    fn every_wit_function_has_a_js_binding() {
        let mut resolve = Resolve::default();
        resolve.push_dir("../wit").unwrap();
        let mut declared = BTreeSet::new();
        for (id, interface) in resolve.interfaces.iter() {
            for name in interface.functions.keys() {
                let mut words = name.split('-');
                let mut camel = words.next().unwrap().to_owned();
                camel.extend(words.map(|w| w[..1].to_uppercase() + &w[1..]));
                declared.insert((resolve.id_of(id).unwrap(), camel));
            }
        }
        let bound: BTreeSet<_> = IMPORTS
            .iter()
            .map(|(module, name, _)| ((*module).to_owned(), (*name).to_owned()))
            .collect();
        assert_eq!(bound, declared);
    }
}
