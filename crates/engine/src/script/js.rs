//! Runs JavaScript on V8.

use std::cell::RefCell;
use std::sync::Once;
use std::time::Instant;

use bevy::prelude::World;
use locus_protocol::{Level, ScriptError};
use v8::{Global, Local, PinScope};

use super::Program;
use super::host::Host;
use super::js_values::{IMPORTS, ToJs, name, string};
use super::watchdog::{BUDGET, Watchdog};
use crate::signal::Call;
use serde_json::Value;

/// The module scripts import.
const MODULE: &str = "locus";

/// One isolate for all scripts of a thread, one context for each script.
struct Js {
    isolate: v8::OwnedIsolate,
    watchdog: Watchdog,
}

thread_local! {
    /// Never dropped: V8 wants a thread's isolates dropped in the reverse order of their making, and there is only one.
    static JS: &'static RefCell<Js> = Box::leak(Box::new(RefCell::new(Js::new())));
}

/// What one call into a script leaves behind besides its result. Lives in the isolate.
struct Entry {
    started: Instant,
    context: Global<v8::Context>,
    rejected: Option<Global<v8::Value>>,
    /// Line and column where the watchdog found the script when it ended it.
    stuck: Option<(usize, usize)>,
}

/// The module `MODULE` of the context that is being started.
struct Library(Global<v8::Module>);

impl Js {
    fn new() -> Self {
        static START: Once = Once::new();
        START.call_once(|| {
            // Math.random gives the same numbers in every new context.
            v8::V8::set_flags_from_string("--random-seed=1");
            // "Unprotected": otherwise only threads started by this one may run V8 on CPUs with memory protection keys.
            let platform = v8::new_unprotected_default_platform(0, false).make_shared();
            v8::V8::initialize_platform(platform);
            v8::V8::initialize();
        });
        let mut isolate = v8::Isolate::new(v8::CreateParams::default());
        isolate.set_slot(Host::new());
        isolate.set_promise_reject_callback(on_reject);
        let handle = isolate.thread_safe_handle();
        let watchdog = Watchdog::new(move || {
            handle.request_interrupt(on_timeout, std::ptr::null_mut());
        });
        Self { isolate, watchdog }
    }

    /// Runs `action` in `context`. When that gives nothing, says why, or `otherwise` if nothing was thrown.
    fn run<T>(
        &mut self,
        path: &str,
        context: &Global<v8::Context>,
        otherwise: &str,
        action: impl for<'s, 'i> FnOnce(&mut PinScope<'s, 'i>) -> Option<T>,
    ) -> Result<T, ScriptError> {
        let Self { isolate, watchdog } = self;
        isolate.set_slot(Entry {
            started: Instant::now(),
            context: context.clone(),
            rejected: None,
            stuck: None,
        });
        let result = {
            v8::scope_with_context!(let scope, isolate, context);
            v8::tc_scope!(let scope, scope);
            let result = watchdog.watch(|| action(scope));
            let call = scope.remove_slot::<Entry>().expect("set above");
            let rejected = call.rejected.map(|value| Local::new(scope, value));
            let failed = |place: Option<(usize, usize)>, text: String| ScriptError {
                line: place.map(|(line, _)| line as u32),
                column: place.map(|(_, column)| column as u32),
                text,
            };
            match (call.stuck, scope.exception().or(rejected), result) {
                (Some(at), ..) => Err(failed(Some(at), format!("ran for more than {BUDGET:?}"))),
                (_, Some(thrown), _) => {
                    let message = (scope.message())
                        .unwrap_or_else(|| v8::Exception::create_message(scope, thrown));
                    let place = place(scope, path, message, thrown);
                    Err(failed(place, thrown.to_rust_string_lossy(scope)))
                }
                (_, _, Some(value)) => Ok(value),
                (_, _, None) => Err(failed(None, otherwise.into())),
            }
        };
        let platform = v8::V8::get_current_platform();
        while v8::Platform::pump_message_loop(&platform, isolate, false) {}
        result
    }

    fn host(&mut self) -> &mut Host {
        self.isolate.get_slot_mut().expect("set at the start")
    }
}

/// Where in the script itself, by line and column.
fn place<'s>(
    scope: &PinScope<'s, '_>,
    path: &str,
    message: Local<'s, v8::Message>,
    thrown: Local<'s, v8::Value>,
) -> Option<(usize, usize)> {
    let file = message.get_script_resource_name(scope);
    if file.is_some_and(|file| file.to_rust_string_lossy(scope) == path) {
        return Some((
            message.get_line_number(scope)?,
            message.get_start_column() + 1,
        ));
    }
    // Thrown by a function of the engine. The stack reads "at tick (scripts/a.ts:2:7)", innermost first.
    let thrown = Local::<v8::Object>::try_from(thrown).ok()?;
    let stack = thrown.get(scope, name(scope, "stack").into())?;
    let stack = stack.to_rust_string_lossy(scope);
    let frame = (stack.lines()).find_map(|line| Some(line.split_once(&format!("{path}:"))?.1))?;
    let mut numbers = frame.split(|c: char| !c.is_ascii_digit()).map(str::parse);
    Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
}

/// Runs on the script's own thread, inside whatever loop it is in.
unsafe extern "C" fn on_timeout(mut isolate: v8::UnsafeRawIsolatePtr, _: *mut std::ffi::c_void) {
    // SAFETY: V8 calls this with the isolate it is running.
    let isolate = unsafe { v8::Isolate::ref_from_raw_isolate_ptr_mut(&mut isolate) };
    v8::scope!(let scope, isolate);
    let context = match scope.get_slot::<Entry>() {
        Some(call) if call.started.elapsed() >= BUDGET => call.context.clone(),
        // The request came late: that script is done, and another call may be running.
        _ => return,
    };
    let context = Local::new(scope, context);
    let scope = &mut v8::ContextScope::new(scope, context);
    let frame =
        v8::StackTrace::current_stack_trace(scope, 1).and_then(|trace| trace.get_frame(scope, 0));
    let at = frame.map_or((0, 0), |frame| {
        (frame.get_line_number(), frame.get_column())
    });
    scope.get_slot_mut::<Entry>().expect("matched above").stuck = Some(at);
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
    if let Some(call) = scope.get_slot_mut::<Entry>() {
        call.rejected = rejected;
    }
}

pub struct JsProgram {
    /// The script's name in errors.
    path: String,
    context: Global<v8::Context>,
    tick: Global<v8::Function>,
    module: Global<v8::Module>,
    functions: Vec<String>,
    /// Moves the script's clock on.
    pass: Global<v8::Function>,
}

/// An exported function of a module that has run.
fn export<'s>(
    scope: &PinScope<'s, '_>,
    module: Local<'s, v8::Module>,
    function: &str,
) -> Option<Global<v8::Function>> {
    let exports = module.get_module_namespace().to_object(scope)?;
    let found = exports.get(scope, name(scope, function).into())?;
    Some(Global::new(
        scope,
        Local::<v8::Function>::try_from(found).ok()?,
    ))
}

/// The names of the functions a module exports for signals.
fn functions(scope: &PinScope, module: Local<v8::Module>) -> Option<Vec<String>> {
    let exports = module.get_module_namespace().to_object(scope)?;
    let names = exports.get_own_property_names(scope, Default::default())?;
    let names = (0..names.length()).filter_map(|index| names.get_index(scope, index));
    let functions =
        names.filter(|name| (exports.get(scope, *name)).is_some_and(|export| export.is_function()));
    let functions = functions.map(|name| name.to_rust_string_lossy(scope));
    Some(functions.filter(|name| name != "tick").collect())
}

impl JsProgram {
    pub fn start(path: &str, source: &str) -> Result<Self, ScriptError> {
        JS.with(|js| {
            let mut js = js.borrow_mut();
            let context = {
                v8::scope!(let scope, &mut js.isolate);
                let context = v8::Context::new(scope, Default::default());
                Global::new(scope, context)
            };
            let started = js.run(
                path,
                &context,
                "the script exports no function `tick`",
                |scope| {
                    let host = v8::Object::new(scope);
                    for (row, (_, function, _)) in IMPORTS.iter().enumerate() {
                        let data = v8::Integer::new_from_unsigned(scope, row as u32).into();
                        let native = v8::Function::builder(dispatch).data(data).build(scope)?;
                        host.set(scope, name(scope, function).into(), native.into());
                    }
                    let global = scope.get_current_context().global(scope);
                    global.set(scope, name(scope, "__host").into(), host.into());

                    let library = compile(scope, MODULE, include_str!("locus.js"))?;
                    library.instantiate_module(scope, resolve)?;
                    library.evaluate(scope)?;
                    let pass = export(scope, library, "__pass")?;
                    let library = Library(Global::new(scope, library));
                    scope.set_slot(library);

                    let module = compile(scope, path, source)?;
                    module.instantiate_module(scope, resolve)?;
                    module.evaluate(scope)?;
                    let tick = export(scope, module, "tick")?;
                    let functions = functions(scope, module)?;
                    Some((tick, Global::new(scope, module), functions, pass))
                },
            );
            let (tick, module, functions, pass) = started?;
            Ok(Self {
                path: path.into(),
                context,
                tick,
                module,
                functions,
                pass,
            })
        })
    }
}

impl JsProgram {
    fn run<T>(
        &self,
        world: &mut World,
        call: impl for<'s, 'i> FnOnce(&mut PinScope<'s, 'i>) -> Option<T>,
    ) -> Result<T, ScriptError> {
        JS.with(|js| {
            let mut js = js.borrow_mut();
            js.host().enter(world);
            let result = js.run(&self.path, &self.context, "the script gave no answer", call);
            js.host().leave(world);
            result
        })
    }
}

impl Program for JsProgram {
    fn tick(&mut self, world: &mut World, mine: &[u64], dt: f32) -> Result<(), ScriptError> {
        self.run(world, |scope| {
            let this = v8::undefined(scope).into();
            let dt = dt.to_js(scope);
            Local::new(scope, &self.pass).call(scope, this, &[dt])?;
            let mine = mine.to_vec().to_js(scope);
            Local::new(scope, &self.tick).call(scope, this, &[mine, dt])?;
            Some(())
        })
    }

    fn functions(&self) -> &[String] {
        &self.functions
    }

    fn receive(&mut self, world: &mut World, call: &Call) -> Result<Value, ScriptError> {
        let answer = self.run(world, |scope| {
            let this = v8::undefined(scope).into();
            let module = Local::new(scope, &self.module);
            let function = export(scope, module, &call.function)?;
            let data = string(scope, &call.data);
            let arguments = [
                call.target.0.to_js(scope),
                v8::json::parse(scope, data)?,
                call.from.0.to_js(scope),
            ];
            let answer = Local::new(scope, &function).call(scope, this, &arguments)?;
            match answer.is_undefined() {
                true => Some(String::new()),
                false => Some(v8::json::stringify(scope, answer)?.to_rust_string_lossy(scope)),
            }
        })?;
        Ok(serde_json::from_str(&answer).unwrap_or_default())
    }

    fn said(&mut self) -> Vec<(Level, String)> {
        JS.with(|js| std::mem::take(&mut js.borrow_mut().host().said))
    }
}

fn compile<'s>(
    scope: &PinScope<'s, '_>,
    path: &str,
    source: &str,
) -> Option<Local<'s, v8::Module>> {
    let path = string(scope, path).into();
    let origin = v8::ScriptOrigin::new(scope, path, 0, 0, false, 0, None, false, false, true, None);
    let source = string(scope, source);
    let mut source = v8::script_compiler::Source::new(source, Some(&origin));
    v8::script_compiler::compile_module(scope, &mut source)
}

fn resolve<'s>(
    context: Local<'s, v8::Context>,
    specifier: Local<'s, v8::String>,
    _: Local<'s, v8::FixedArray>,
    _: Local<'s, v8::Module>,
) -> Option<Local<'s, v8::Module>> {
    v8::callback_scope!(unsafe scope, context);
    let wanted = specifier.to_rust_string_lossy(scope);
    if wanted == MODULE {
        let library = scope.get_slot::<Library>().expect("set before any script");
        let library = library.0.clone();
        return Some(Local::new(scope, library));
    }
    let text =
        format!("there is no module {wanted:?}: a script is one file and imports only {MODULE:?}");
    let error = v8::Exception::error(scope, string(scope, &text));
    scope.throw_exception(error);
    None
}

/// The one function V8 calls; its data is the row in `IMPORTS`.
fn dispatch<'s>(
    scope: &mut PinScope<'s, '_>,
    args: v8::FunctionCallbackArguments<'s>,
    mut result: v8::ReturnValue<'s, v8::Value>,
) {
    let row = args.data().uint32_value(scope).expect("set at the start");
    match IMPORTS[row as usize].2(scope, &args) {
        Ok(value) => result.set(value),
        Err(error) => {
            scope.throw_exception(error);
        }
    }
}
