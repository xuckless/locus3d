//! QuickJS, embedded through rquickjs.

use crate::{Js, world};
use rquickjs::{
    BigInt, CatchResultExt, Context, Ctx, Function, Object, Result, Runtime, TypedArray,
};

pub struct QuickJs(Context);

fn id(value: BigInt) -> Result<u64> {
    value.to_i64().map(|bits| bits as u64)
}
fn get_transform<'js>(ctx: Ctx<'js>, entity: BigInt<'js>) -> Result<Object<'js>> {
    let mut values = world::read(id(entity)?).into_iter();
    let whole = Object::new(ctx.clone())?;
    for (part, fields) in world::SHAPE {
        let object = Object::new(ctx.clone())?;
        for (field, value) in fields.iter().zip(&mut values) {
            object.set(*field, value)?;
        }
        whole.set(part, object)?;
    }
    Ok(whole)
}
fn set_transform<'js>(entity: BigInt<'js>, whole: Object<'js>) -> Result<()> {
    let mut transform = [0.0; 10];
    let mut slots = transform.iter_mut();
    for (part, fields) in world::SHAPE {
        let object: Object = whole.get(part)?;
        for (field, slot) in fields.iter().zip(&mut slots) {
            *slot = object.get::<_, f64>(*field)? as f32;
        }
    }
    world::write(id(entity)?, transform);
    Ok(())
}

impl QuickJs {
    pub fn create() -> Self {
        let context = Context::full(&Runtime::new().unwrap()).unwrap();
        context
            .with(|ctx| -> Result<()> {
                let global = ctx.globals();
                global.set("query", Function::new(ctx.clone(), query)?)?;
                global.set(
                    "readTransforms",
                    Function::new(ctx.clone(), read_transforms)?,
                )?;
                global.set(
                    "writeTransforms",
                    Function::new(ctx.clone(), write_transforms)?,
                )?;
                global.set("getTransform", Function::new(ctx.clone(), get_transform)?)?;
                global.set("setTransform", Function::new(ctx.clone(), set_transform)?)
            })
            .unwrap();
        Self(context)
    }
}

fn slice<'a, T: bytemuck::Pod>(array: &'a TypedArray<'_, T>) -> &'a [T] {
    // SAFETY: no JavaScript runs while a host function reads the array.
    bytemuck::cast_slice(unsafe { array.as_bytes() }.expect("not detached"))
}
fn query(ctx: Ctx<'_>) -> Result<TypedArray<'_, u64>> {
    TypedArray::new(ctx, world::query())
}
fn read_transforms<'js>(ctx: Ctx<'js>, ids: TypedArray<'js, u64>) -> Result<TypedArray<'js, f32>> {
    TypedArray::new(ctx, world::read_all(slice(&ids)))
}
fn write_transforms<'js>(ids: TypedArray<'js, u64>, values: TypedArray<'js, f32>) {
    world::write_all(slice(&ids), slice(&values));
}

impl Js for QuickJs {
    fn eval(&mut self, source: &str) {
        self.0
            .with(|ctx| ctx.eval::<(), _>(source).catch(&ctx).unwrap());
    }
    fn call(&mut self, function: &str, dt: f64) {
        self.0.with(|ctx| {
            let callee: Function = ctx.globals().get(function).unwrap();
            callee.call::<_, ()>((dt,)).catch(&ctx).unwrap();
        });
    }
}
