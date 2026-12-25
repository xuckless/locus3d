//! Runs JavaScript on V8.

use std::cell::RefCell;
use std::path::Path;
use std::sync::Once;
use std::time::Instant;

use bevy::prelude::World;
use locus_protocol::{Level, ScriptError};
use v8::{Global, Local, PinScope};

use super::build::{self, Artifact, unplaced};
use super::host::Host;
use super::js_values::{IMPORTS, ToJs, name, string};
use super::watchdog::{BUDGET, Watchdog};
use super::{Failure, Program, Sources};
use crate::signal::Call;
use serde_json::Value;

/// The module scripts import.
const MODULE: &str = "locus";
/// What else they can: files of the project that end so.
const IMPORTABLE: [&str; 3] = ["ts", "js", "json"];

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
    /// Where the watchdog found the script when it ended it.
    stuck: Option<Place>,
}

/// File, line and column.
type Place = (String, usize, usize);

/// The modules of the context that is being started, by their paths in the project; `MODULE` under its name.
#[derive(Default)]
struct Modules(Vec<(String, Global<v8::Module>)>);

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
    ) -> Result<T, Failure> {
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
            let failed = |place: Option<Place>, text: String| Failure {
                at: (place.as_ref().map(|(file, ..)| file.clone())).filter(|file| file != path),
                error: ScriptError {
                    line: place.as_ref().map(|&(_, line, _)| line as u32),
                    column: place.map(|(.., column)| column as u32),
                    text,
                },
            };
            match (call.stuck, scope.exception().or(rejected), result) {
                (Some(at), ..) => Err(failed(Some(at), format!("ran for more than {BUDGET:?}"))),
                (_, Some(thrown), _) => {
                    let message = (scope.message())
                        .unwrap_or_else(|| v8::Exception::create_message(scope, thrown));
                    let place = place(scope, message, thrown);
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

/// Whether a name that V8 has for code is that of a file of the project.
fn is_own(file: &str) -> bool {
    (file.rsplit_once('.')).is_some_and(|(_, extension)| IMPORTABLE.contains(&extension))
}

/// Where in the script's own files, by file, line and column.
fn place<'s>(
    scope: &PinScope<'s, '_>,
    message: Local<'s, v8::Message>,
    thrown: Local<'s, v8::Value>,
) -> Option<Place> {
    let file = message.get_script_resource_name(scope);
    let file = file.map(|file| file.to_rust_string_lossy(scope));
    if let Some(file) = file.filter(|file| is_own(file)) {
        return Some((
            file,
            message.get_line_number(scope)?,
            message.get_start_column() + 1,
        ));
    }
    // Thrown by a function of the engine. The stack reads "at tick (scripts/a.ts:2:7)", innermost first.
    let thrown = Local::<v8::Object>::try_from(thrown).ok()?;
    let stack = thrown.get(scope, name(scope, "stack").into())?;
    let stack = stack.to_rust_string_lossy(scope);
    stack.lines().find_map(|line| {
        let mut parts = line.trim_end_matches(')').rsplitn(3, ':');
        let column = parts.next()?.parse().ok()?;
        let row = parts.next()?.parse().ok()?;
        let rest = parts.next()?;
        let file = rest.split_once(" (").map(|(_, file)| file);
        let file = file.unwrap_or_else(|| rest.trim_start().trim_start_matches("at "));
        is_own(file).then(|| (file.to_owned(), row, column))
    })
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
    let at = frame.map_or_else(Default::default, |frame| {
        let file = frame.get_script_name_or_source_url(scope);
        let file = file.map(|file| file.to_rust_string_lossy(scope));
        (
            file.unwrap_or_default(),
            frame.get_line_number(),
            frame.get_column(),
        )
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
    /// `source` is the script itself; what it imports is read into `sources`, or taken from there if it was read before.
    pub fn start(
        project: &Path,
        path: &str,
        source: &str,
        sources: &mut Sources,
    ) -> Result<Self, Failure> {
        JS.with(|js| {
            let mut js = js.borrow_mut();
            let context = {
                v8::scope!(let scope, &mut js.isolate);
                let context = v8::Context::new(scope, Default::default());
                Global::new(scope, context)
            };
            // Why a file that is imported can't be had: V8 knows nothing of it.
            let mut missing = None;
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
                    let mut modules = Modules::default();
                    modules
                        .0
                        .push((MODULE.into(), Global::new(scope, library)));

                    let module = compile(scope, path, source)?;
                    modules.0.push((path.into(), Global::new(scope, module)));
                    // Those that are found are added behind, and looked through in turn: each is loaded once.
                    let mut next = 1;
                    while next < modules.0.len() {
                        let from = modules.0[next].0.clone();
                        let module = Local::new(scope, &modules.0[next].1);
                        next += 1;
                        let requests = module.get_module_requests();
                        for index in 0..requests.length() {
                            let request = requests.get(scope, index)?;
                            let request = Local::<v8::ModuleRequest>::try_from(request).ok()?;
                            let wanted = request.get_specifier().to_rust_string_lossy(scope);
                            let found = target(&from, &wanted).and_then(|file| {
                                if modules.0.iter().any(|(known, _)| *known == file) {
                                    return Ok(None);
                                }
                                let text = imported(project, &file, sources)?;
                                Ok(Some((file, text)))
                            });
                            match found {
                                Ok(None) => {}
                                Ok(Some((file, text))) => {
                                    let module = compile(scope, &file, &text)?;
                                    modules.0.push((file, Global::new(scope, module)));
                                }
                                Err(mut failure) => {
                                    // What has no place of its own is the fault of the line that imports.
                                    if failure.at.is_none() {
                                        let offset = request.get_source_offset();
                                        let at = module.source_offset_to_location(offset);
                                        failure.at = Some(from.clone());
                                        failure.error.line = Some(at.get_line_number() as u32 + 1);
                                        failure.error.column =
                                            Some(at.get_column_number() as u32 + 1);
                                    }
                                    missing = Some(failure);
                                    return None;
                                }
                            }
                        }
                    }
                    scope.set_slot(modules);
                    module.instantiate_module(scope, resolve)?;
                    module.evaluate(scope)?;
                    let tick = export(scope, module, "tick")?;
                    let functions = functions(scope, module)?;
                    Some((tick, Global::new(scope, module), functions, pass))
                },
            );
            if let Some(mut failure) = missing {
                failure.at = failure.at.filter(|at| at != path);
                return Err(failure);
            }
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

/// The file that `from` means when it imports `wanted`, by its path in the project.
fn target(from: &str, wanted: &str) -> Result<String, Failure> {
    let refused = |why: &str| Failure::from(unplaced(format!("{wanted:?} {why}")));
    if wanted == MODULE {
        return Ok(MODULE.into());
    }
    if !wanted.starts_with("./") && !wanted.starts_with("../") {
        return Err(unplaced(format!(
            "there is no module {wanted:?}: a script imports {MODULE:?}, and files of the project by their way from it, such as \"./rules.ts\""
        ))
        .into());
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in wanted.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts
                    .pop()
                    .ok_or_else(|| refused("leads out of the project"))?;
            }
            name => parts.push(name),
        }
    }
    let file = parts.join("/");
    match is_own(&file) {
        true => Ok(file),
        false => Err(refused(
            "names no file that can be imported: write the whole name, ending in .ts, .js or .json",
        )),
    }
}

/// What V8 compiles for an imported file.
fn imported(project: &Path, file: &str, sources: &mut Sources) -> Result<String, Failure> {
    let read = sources
        .entry(file.to_owned())
        .or_insert_with(|| super::read(project, file));
    let bytes = read
        .clone()
        .map_err(|error| unplaced(format!("{file} {error}")))?;
    let inside = |error| Failure {
        at: Some(file.to_owned()),
        error,
    };
    if file.ends_with(".json") {
        let text = build::text_of(bytes).map_err(inside)?;
        serde_json::from_str::<serde::de::IgnoredAny>(&text)
            .map_err(|error| inside(crate::graph::misread(&error)))?;
        // As data: in the code itself a key such as "__proto__" would mean something else.
        let quoted = serde_json::to_string(&text).expect("a string is JSON");
        return Ok(format!("export default JSON.parse({quoted});"));
    }
    match build::build_js(bytes).map_err(inside)? {
        Artifact::JavaScript(text) => Ok(text),
        Artifact::Component(_) => unreachable!("JavaScript makes JavaScript"),
    }
}

impl JsProgram {
    fn run<T>(
        &self,
        world: &mut World,
        call: impl for<'s, 'i> FnOnce(&mut PinScope<'s, 'i>) -> Option<T>,
    ) -> Result<T, Failure> {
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
    fn tick(&mut self, world: &mut World, mine: &[u64], dt: f32) -> Result<(), Failure> {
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

    fn receive(&mut self, world: &mut World, call: &Call) -> Result<Value, Failure> {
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

/// All was loaded before, so this only says which of them is meant.
fn resolve<'s>(
    context: Local<'s, v8::Context>,
    specifier: Local<'s, v8::String>,
    _: Local<'s, v8::FixedArray>,
    referrer: Local<'s, v8::Module>,
) -> Option<Local<'s, v8::Module>> {
    v8::callback_scope!(unsafe scope, context);
    let wanted = specifier.to_rust_string_lossy(scope);
    // `MODULE` itself imports nothing.
    let modules = scope.get_slot::<Modules>()?.0.clone();
    let from = modules
        .iter()
        .find(|(_, module)| Local::new(scope, module) == referrer)?;
    let file = target(&from.0, &wanted).ok()?;
    let found = modules.iter().find(|(known, _)| *known == file)?;
    Some(Local::new(scope, &found.1))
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
