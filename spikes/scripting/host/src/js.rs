//! Runs JavaScript on Lumen. Values cross in the shapes `jco guest-types` declares for the WIT,
//! so the generated `.d.ts` is the truth for scripts.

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
};
use bevy::prelude::World;
use lumen::{
    Completion, Engine,
    embed::{Ctx, NativeFn, Value},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
};

type Js<T> = Result<T, Value>;

pub struct Import {
    /// The WIT interface, which is also the module name scripts import.
    pub module: &'static str,
    global: &'static str,
    pub functions: &'static [(&'static str, usize, NativeFn)],
}

/// Every WIT import, by its JavaScript name. A new WIT function needs a row here;
/// `every_wit_function_has_a_js_binding` fails without it.
pub const IMPORTS: &[Import] = &[
    Import {
        module: "locus:script/ecs@0.1.0",
        global: "__locus_ecs",
        functions: &[
            ("query", 1, query),
            ("getTransform", 1, get_transform),
            ("setTransform", 2, set_transform),
            ("readTransforms", 1, read_transforms),
            ("writeTransforms", 2, write_transforms),
            ("spawn", 2, spawn),
            ("despawn", 1, despawn),
        ],
    },
    Import {
        module: "locus:script/logging@0.1.0",
        global: "__locus_logging",
        functions: &[("log", 2, log)],
    },
];

pub struct JsProgram {
    engine: Engine,
    tick: Value,
}

impl JsProgram {
    pub fn start(path: &Path, source: &str) -> Result<Self, ScriptError> {
        guarded(path, Stage::Load, || {
            let mut engine = Engine::new();
            engine.ctx().op_state().put(EcsHost::new(path.to_owned()));
            for import in IMPORTS {
                engine.define_namespace(import.global, import.functions);
            }
            let key = path.to_string_lossy();
            let loaded = engine.eval_module(source, &key, |name, _| {
                let import = IMPORTS.iter().find(|import| import.module == name)?;
                let exports = import.functions.iter().map(|(name, ..)| {
                    format!("export const {name} = globalThis.{}.{name};", import.global)
                });
                Some((name.to_owned(), exports.collect()))
            });
            let namespace = match (loaded, engine.module_namespace(&key)) {
                (Err(error), _) => {
                    let at = At::Line {
                        line: error.line,
                        column: None,
                    };
                    return Err(fail(path, Stage::Load, at, error.message));
                }
                (_, Err(thrown)) => {
                    return Err(described(path, Stage::Load, engine.ctx(), &thrown));
                }
                (Ok(Completion::Throw { name, message }), _) => {
                    return Err(fail(
                        path,
                        Stage::Load,
                        At::Unknown,
                        format!("{name}: {message}"),
                    ));
                }
                (Ok(Completion::Value(_)), Ok(namespace)) => namespace.unwrap_or(Value::Undefined),
            };
            match engine.ctx().member_get(&namespace, "tick") {
                Ok(tick) if tick.is_callable() => Ok(Self { engine, tick }),
                _ => Err(fail(
                    path,
                    Stage::Load,
                    At::Unknown,
                    "the script does not export tick(dt)",
                )),
            }
        })
    }
}

impl Program for JsProgram {
    fn tick(&mut self, path: &Path, world: &mut World, dt: f32) -> Result<(), ScriptError> {
        host(self.engine.ctx()).enter(world);
        let engine = &mut self.engine;
        let result = guarded(path, Stage::Tick, || {
            let called =
                engine.call_function(&self.tick, Value::Undefined, &[Value::Num(dt.into())]);
            engine.run_microtasks();
            let rejected = engine.take_unhandled_rejections().into_iter().next();
            match called.err().or(rejected) {
                Some(thrown) => Err(described(path, Stage::Tick, engine.ctx(), &thrown)),
                None => Ok(()),
            }
        });
        host(self.engine.ctx()).leave(world);
        result
    }
}

/// Lumen is young and has open bugs that panic; one must not take the game down.
fn guarded<T>(
    path: &Path,
    stage: Stage,
    run: impl FnOnce() -> Result<T, ScriptError>,
) -> Result<T, ScriptError> {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|panic| {
        let text = panic.downcast_ref::<String>().map(String::as_str);
        let text = text
            .or(panic.downcast_ref::<&str>().copied())
            .unwrap_or("no message");
        Err(fail(
            path,
            stage,
            At::Unknown,
            format!("Lumen panicked: {text}"),
        ))
    })
}

fn described(path: &Path, stage: Stage, ctx: &mut Ctx, thrown: &Value) -> ScriptError {
    let mut text = |value: Js<Value>| {
        value
            .and_then(|v| ctx.coerce_string(&v))
            .unwrap_or_default()
            .to_string()
    };
    let message = text(Ok(thrown.clone()));
    let frame = ctx
        .error_frames_for_host(thrown)
        .and_then(|frames| ctx.member_get_index(&frames, 0).ok())
        .and_then(|frame| {
            if let Value::Str(name) = frame {
                Some(name.to_string())
            } else {
                None
            }
        });
    // Top-level statements are framed "path:line"; functions only by name.
    let at = frame.map_or(At::Unknown, |frame| {
        let line = frame
            .strip_prefix(&*path.to_string_lossy())
            .and_then(|rest| rest[1..].parse().ok());
        line.map_or(At::Function(frame), |line| At::Line { line, column: None })
    });
    fail(path, stage, at, message)
}

fn host(ctx: &mut Ctx) -> &mut EcsHost {
    ctx.host_mut()
        .expect("the host state is installed before any script runs")
}

/// A WIT `result` error is thrown as `Error & { payload }`; a trap as a plain `Error`.
fn finish<T>(ctx: &mut Ctx, outcome: wasmtime::Result<Result<T, EcsError>>) -> Js<T> {
    match outcome {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            let thrown = ctx.make_error("Error", error.name());
            ctx.member_set(&thrown, "payload", Value::str(error.name()))?;
            Err(thrown)
        }
        Err(trap) => Err(ctx.make_error("Error", trap.to_string())),
    }
}

fn arg(args: &[Value], index: usize) -> &Value {
    args.get(index).unwrap_or(&Value::Undefined)
}

fn entity(ctx: &mut Ctx, value: &Value) -> Js<u64> {
    let bits = value.bigint_as_i64();
    bits.map(|bits| bits as u64)
        .ok_or_else(|| ctx.make_error("TypeError", "an entity is a bigint"))
}

fn strings(ctx: &mut Ctx, list: &Value) -> Js<Vec<String>> {
    let length = ctx.member_get(list, "length")?;
    let length = ctx.coerce_number(&length)? as usize;
    (0..length)
        .map(|i| {
            let item = ctx.member_get_index(list, i)?;
            ctx.coerce_string(&item).map(|text| text.to_string())
        })
        .collect()
}

/// Copies a typed array out of the engine. `kind` is N-API's element code, which Lumen reuses.
fn elements<T: bytemuck::Pod>(ctx: &mut Ctx, value: &Value, kind: u8, name: &str) -> Js<Vec<T>> {
    match ctx.typed_array_raw(value) {
        Some((found, ..)) if found == kind => Ok(bytemuck::pod_collect_to_vec(
            &ctx.typed_array_bytes(value).unwrap_or_default(),
        )),
        _ => Err(ctx.make_error("TypeError", format!("expected a {name}"))),
    }
}
const F32: (u8, &str) = (7, "Float32Array");
const U64: (u8, &str) = (10, "BigUint64Array");

fn typed_array<T: bytemuck::Pod>(ctx: &mut Ctx, name: &str, items: &[T]) -> Js<Value> {
    let global = ctx.global_this();
    let constructor = ctx.member_get(&global, name)?;
    let array = ctx.construct_value(constructor, &[Value::Num(items.len() as f64)])?;
    ctx.typed_array_set_bytes(&array, bytemuck::cast_slice(items));
    Ok(array)
}

fn object<const N: usize>(ctx: &mut Ctx, fields: [(&str, Value); N]) -> Js<Value> {
    let object = Value::Obj(ctx.new_object());
    for (name, value) in fields {
        ctx.member_set(&object, name, value)?;
    }
    Ok(object)
}

fn numbers<const N: usize>(
    ctx: &mut Ctx,
    parent: &Value,
    field: &str,
    names: [&str; N],
) -> Js<[f32; N]> {
    let object = ctx.member_get(parent, field)?;
    let mut numbers = [0.0; N];
    for (number, name) in numbers.iter_mut().zip(names) {
        let value = ctx.member_get(&object, name)?;
        *number = ctx.coerce_number(&value)? as f32;
    }
    Ok(numbers)
}

fn transform(ctx: &mut Ctx, value: &Value) -> Js<wit::ecs::Transform> {
    let vec3 = |[x, y, z]: [f32; 3]| wit::ecs::Vec3 { x, y, z };
    let translation = vec3(numbers(ctx, value, "translation", ["x", "y", "z"])?);
    let [x, y, z, w] = numbers(ctx, value, "rotation", ["x", "y", "z", "w"])?;
    let scale = vec3(numbers(ctx, value, "scale", ["x", "y", "z"])?);
    Ok(wit::ecs::Transform {
        translation,
        rotation: wit::ecs::Quat { x, y, z, w },
        scale,
    })
}

fn query(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let names = strings(ctx, arg(args, 0))?;
    let found = host(ctx).query(names);
    let found = finish(ctx, found)?;
    typed_array(ctx, U64.1, &found)
}

fn get_transform(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let entity = entity(ctx, arg(args, 0))?;
    let found = host(ctx).get_transform(entity);
    let t = finish(ctx, found)?;
    let number = |n: f32| Value::Num(n.into());
    let vec3 = |v: wit::ecs::Vec3| [("x", number(v.x)), ("y", number(v.y)), ("z", number(v.z))];
    let r = t.rotation;
    let translation = object(ctx, vec3(t.translation))?;
    let rotation = object(
        ctx,
        [
            ("x", number(r.x)),
            ("y", number(r.y)),
            ("z", number(r.z)),
            ("w", number(r.w)),
        ],
    )?;
    let scale = object(ctx, vec3(t.scale))?;
    object(
        ctx,
        [
            ("translation", translation),
            ("rotation", rotation),
            ("scale", scale),
        ],
    )
}

fn set_transform(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let entity = entity(ctx, arg(args, 0))?;
    let value = transform(ctx, arg(args, 1))?;
    let done = host(ctx).set_transform(entity, value);
    finish(ctx, done).map(|()| Value::Undefined)
}

fn read_transforms(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let entities = elements(ctx, arg(args, 0), U64.0, U64.1)?;
    let found = host(ctx).read_transforms(entities);
    let floats = finish(ctx, found)?;
    typed_array(ctx, F32.1, &floats)
}

fn write_transforms(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let entities = elements(ctx, arg(args, 0), U64.0, U64.1)?;
    let values = elements(ctx, arg(args, 1), F32.0, F32.1)?;
    let done = host(ctx).write_transforms(entities, values);
    finish(ctx, done).map(|()| Value::Undefined)
}

fn spawn(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let names = strings(ctx, arg(args, 0))?;
    let at = transform(ctx, arg(args, 1))?;
    let spawned = host(ctx).spawn(names, at);
    finish(ctx, spawned).map(Value::bigint_from_u64)
}

fn despawn(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let entity = entity(ctx, arg(args, 0))?;
    let done = host(ctx).despawn(entity);
    finish(ctx, done).map(|()| Value::Undefined)
}

fn log(ctx: &mut Ctx, _: Value, args: &[Value]) -> Js<Value> {
    let level = match &*ctx.coerce_string(arg(args, 0))? {
        "info" => Level::Info,
        "warn" => Level::Warn,
        "error" => Level::Error,
        other => return Err(ctx.make_error("TypeError", format!("unknown log level {other}"))),
    };
    let message = ctx.coerce_string(arg(args, 1))?.to_string();
    let done = host(ctx).log(level, message).map(Ok);
    finish(ctx, done).map(|()| Value::Undefined)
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
            .flat_map(|i| {
                i.functions
                    .iter()
                    .map(|(name, ..)| (i.module.to_owned(), (*name).to_owned()))
            })
            .collect();
        assert_eq!(bound, declared);
    }
}
