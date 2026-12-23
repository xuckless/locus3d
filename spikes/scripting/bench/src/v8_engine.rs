//! V8, embedded through the v8 crate (rusty_v8) and its prebuilt library.

use crate::{Js, world};
use std::{rc::Rc, sync::Once};
use v8::{Global, Local, PinScope};

pub struct V8 {
    context: Global<v8::Context>,
    isolate: v8::OwnedIsolate,
}

/// Property names, internalised once per isolate.
struct Names(Vec<(Global<v8::String>, Vec<Global<v8::String>>)>);

/// Lets V8 own a Rust buffer without copying it.
struct Owned<T>(Vec<T>);
impl<T: bytemuck::Pod> AsMut<[u8]> for Owned<T> {
    fn as_mut(&mut self) -> &mut [u8] {
        bytemuck::cast_slice_mut(&mut self.0)
    }
}

fn buffer<'s, T: bytemuck::Pod>(
    scope: &PinScope<'s, '_>,
    items: Vec<T>,
) -> Local<'s, v8::ArrayBuffer> {
    let store = v8::ArrayBuffer::new_backing_store_from_bytes(Box::new(Owned(items)));
    v8::ArrayBuffer::with_backing_store(scope, &store.make_shared())
}

/// SAFETY: the caller must not run JavaScript while it holds the slice.
unsafe fn view<'a, T: bytemuck::Pod>(value: Local<'a, v8::Value>) -> &'a [T] {
    let array: Local<v8::ArrayBufferView> = value.try_into().expect("a typed array");
    match array.byte_length() {
        0 => &[],
        bytes => unsafe { std::slice::from_raw_parts(array.data().cast(), bytes / size_of::<T>()) },
    }
}

fn id(value: Local<v8::Value>) -> u64 {
    Local::<v8::BigInt>::try_from(value)
        .expect("an entity")
        .u64_value()
        .0
}

type Args<'s> = v8::FunctionCallbackArguments<'s>;
type Return<'s> = v8::ReturnValue<'s, v8::Value>;

fn query<'s>(scope: &mut PinScope<'s, '_>, _: Args<'s>, mut result: Return<'s>) {
    let ids = world::query();
    let length = ids.len();
    let buffer = buffer(scope, ids);
    result.set(
        v8::BigUint64Array::new(scope, buffer, 0, length)
            .unwrap()
            .into(),
    );
}
fn read_transforms<'s>(scope: &mut PinScope<'s, '_>, args: Args<'s>, mut result: Return<'s>) {
    // SAFETY: nothing below runs JavaScript before the slice is dropped.
    let floats = world::read_all(unsafe { view(args.get(0)) });
    let length = floats.len();
    let buffer = buffer(scope, floats);
    result.set(
        v8::Float32Array::new(scope, buffer, 0, length)
            .unwrap()
            .into(),
    );
}
fn write_transforms<'s>(_: &mut PinScope<'s, '_>, args: Args<'s>, _: Return<'s>) {
    // SAFETY: nothing here runs JavaScript.
    world::write_all(unsafe { view(args.get(0)) }, unsafe { view(args.get(1)) });
}
fn get_transform<'s>(scope: &mut PinScope<'s, '_>, args: Args<'s>, mut result: Return<'s>) {
    let mut values = world::read(id(args.get(0))).into_iter();
    let names = scope.get_slot::<Rc<Names>>().unwrap().clone();
    let whole = v8::Object::new(scope);
    for (part, fields) in &names.0 {
        let object = v8::Object::new(scope);
        for (field, value) in fields.iter().zip(&mut values) {
            let value = v8::Number::new(scope, value.into());
            object.set(scope, Local::new(scope, field).into(), value.into());
        }
        whole.set(scope, Local::new(scope, part).into(), object.into());
    }
    result.set(whole.into());
}
fn set_transform<'s>(scope: &mut PinScope<'s, '_>, args: Args<'s>, _: Return<'s>) {
    let names = scope.get_slot::<Rc<Names>>().unwrap().clone();
    let whole = args.get(1).to_object(scope).unwrap();
    let mut transform = [0.0; 10];
    let mut slots = transform.iter_mut();
    for (part, fields) in &names.0 {
        let object = whole.get(scope, Local::new(scope, part).into()).unwrap();
        let object = object.to_object(scope).unwrap();
        for (field, slot) in fields.iter().zip(&mut slots) {
            let value = object.get(scope, Local::new(scope, field).into()).unwrap();
            *slot = value.number_value(scope).unwrap() as f32;
        }
    }
    world::write(id(args.get(0)), transform);
}

fn name<'s>(scope: &PinScope<'s, '_, ()>, text: &str) -> Local<'s, v8::String> {
    v8::String::new_from_utf8(scope, text.as_bytes(), v8::NewStringType::Internalized).unwrap()
}

impl V8 {
    /// A fresh isolate, so nothing compiled is shared. `flags` count only for the first one in a
    /// process, because V8 starts once.
    pub fn new(flags: &str) -> Self {
        static START: Once = Once::new();
        START.call_once(|| {
            v8::V8::set_flags_from_string(flags);
            v8::V8::initialize_platform(v8::new_default_platform(0, false).make_shared());
            v8::V8::initialize();
        });
        let mut isolate = v8::Isolate::new(v8::CreateParams::default());
        let (context, names) = {
            v8::scope!(let scope, &mut isolate);
            let context = v8::Context::new(scope, Default::default());
            let scope = &mut v8::ContextScope::new(scope, context);
            let functions = [
                ("query", v8::Function::new(scope, query)),
                ("readTransforms", v8::Function::new(scope, read_transforms)),
                (
                    "writeTransforms",
                    v8::Function::new(scope, write_transforms),
                ),
                ("getTransform", v8::Function::new(scope, get_transform)),
                ("setTransform", v8::Function::new(scope, set_transform)),
            ];
            for (label, function) in functions {
                let key = name(scope, label);
                context
                    .global(scope)
                    .set(scope, key.into(), function.unwrap().into());
            }
            let global = |text: &&str| {
                let local = name(scope, text);
                Global::new(scope, local)
            };
            let shape = world::SHAPE.iter();
            let names =
                shape.map(|(part, fields)| (global(part), fields.iter().map(global).collect()));
            (Global::new(scope, context), Names(names.collect()))
        };
        isolate.set_slot(Rc::new(names));
        Self { context, isolate }
    }

    /// Runs `action` in the context, then lets V8 finish its foreground tasks, as a game loop would.
    fn enter(
        &mut self,
        action: impl for<'s> FnOnce(&mut PinScope<'s, '_>) -> Option<Local<'s, v8::Value>>,
    ) {
        {
            v8::scope_with_context!(let scope, &mut self.isolate, &self.context);
            v8::tc_scope!(let scope, scope);
            if action(scope).is_none() {
                let message = scope
                    .message()
                    .map(|m| m.get(scope).to_rust_string_lossy(scope));
                panic!("{}", message.unwrap_or_default());
            }
        }
        let platform = v8::V8::get_current_platform();
        while v8::Platform::pump_message_loop(&platform, &self.isolate, false) {}
    }
}

impl Js for V8 {
    fn eval(&mut self, source: &str) {
        self.enter(|scope| {
            let source = v8::String::new(scope, source)?;
            v8::Script::compile(scope, source, None)?.run(scope)
        });
    }
    fn call(&mut self, function: &str, dt: f64) {
        self.enter(|scope| {
            let global = scope.get_current_context().global(scope);
            let key = name(scope, function);
            let callee: Local<v8::Function> = global.get(scope, key.into())?.try_into().ok()?;
            let dt = v8::Number::new(scope, dt);
            callee.call(scope, global.into(), &[dt.into()])
        });
    }
}
