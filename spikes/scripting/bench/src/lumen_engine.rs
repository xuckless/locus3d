//! Lumen, embedded.

use crate::{Js, world};
use lumen::{
    Completion, Engine,
    bytecode::Tier,
    embed::{Ctx, Value},
};

pub struct Lumen(Engine);

type R = Result<Value, Value>;

fn arg(args: &[Value], i: usize) -> &Value {
    args.get(i).unwrap_or(&Value::Undefined)
}
fn ids(ctx: &Ctx, value: &Value) -> Vec<u64> {
    bytemuck::pod_collect_to_vec(&ctx.typed_array_bytes(value).unwrap())
}
fn array<T: bytemuck::Pod>(ctx: &mut Ctx, name: &str, items: &[T]) -> R {
    let global = ctx.global_this();
    let constructor = ctx.member_get(&global, name)?;
    let array = ctx.construct_value(constructor, &[Value::Num(items.len() as f64)])?;
    ctx.typed_array_set_bytes(&array, bytemuck::cast_slice(items));
    Ok(array)
}
fn query(ctx: &mut Ctx, _: Value, _: &[Value]) -> R {
    array(ctx, "BigUint64Array", &world::query())
}
fn read_transforms(ctx: &mut Ctx, _: Value, args: &[Value]) -> R {
    let ids = ids(ctx, arg(args, 0));
    array(ctx, "Float32Array", &world::read_all(&ids))
}
fn write_transforms(ctx: &mut Ctx, _: Value, args: &[Value]) -> R {
    let values: Vec<f32> =
        bytemuck::pod_collect_to_vec(&ctx.typed_array_bytes(arg(args, 1)).unwrap());
    world::write_all(&ids(ctx, arg(args, 0)), &values);
    Ok(Value::Undefined)
}
fn get_transform(ctx: &mut Ctx, _: Value, args: &[Value]) -> R {
    let mut values = world::read(arg(args, 0).bigint_as_i64().unwrap() as u64).into_iter();
    let whole = Value::Obj(ctx.new_object());
    for (part, fields) in world::SHAPE {
        let object = Value::Obj(ctx.new_object());
        for (field, value) in fields.iter().zip(&mut values) {
            ctx.member_set(&object, field, Value::Num(value.into()))?;
        }
        ctx.member_set(&whole, part, object)?;
    }
    Ok(whole)
}
fn set_transform(ctx: &mut Ctx, _: Value, args: &[Value]) -> R {
    let mut transform = [0.0; 10];
    let mut slots = transform.iter_mut();
    for (part, fields) in world::SHAPE {
        let object = ctx.member_get(arg(args, 1), part)?;
        for (field, slot) in fields.iter().zip(&mut slots) {
            let value = ctx.member_get(&object, field)?;
            *slot = ctx.coerce_number(&value)? as f32;
        }
    }
    world::write(arg(args, 0).bigint_as_i64().unwrap() as u64, transform);
    Ok(Value::Undefined)
}

impl Lumen {
    pub fn new(tier: Tier) -> Self {
        let mut engine = Engine::new();
        engine.set_tier(tier);
        engine.define_global("query", 0, query);
        engine.define_global("readTransforms", 1, read_transforms);
        engine.define_global("writeTransforms", 2, write_transforms);
        engine.define_global("getTransform", 1, get_transform);
        engine.define_global("setTransform", 2, set_transform);
        Self(engine)
    }
}

impl Js for Lumen {
    fn eval(&mut self, source: &str) {
        match self.0.eval(source, false) {
            Ok(Completion::Value(_)) => {}
            Ok(Completion::Throw { name, message }) => panic!("{name}: {message}"),
            Err(error) => panic!("{error:?}"),
        }
    }
    fn call(&mut self, function: &str, dt: f64) {
        let global = self.0.global_this();
        let callee = self.0.ctx().member_get(&global, function).ok().unwrap();
        if let Err(thrown) = self
            .0
            .call_function(&callee, Value::Undefined, &[Value::Num(dt)])
        {
            panic!(
                "{}",
                self.0.ctx().coerce_string(&thrown).unwrap_or_default()
            );
        }
    }
}
