//! JavaScriptCore, embedded through its C API (JSBase.h, JSObjectRef.h, JSTypedArray.h, JSValueRef.h).

use crate::{Js, world};
use std::{
    ffi::{CString, c_char, c_int, c_uint, c_void},
    ptr::{null, null_mut},
    slice,
};

type Context = *mut c_void;
type Value = *const c_void;
type Object = *mut c_void;
type Str = *mut c_void;
type Callback = extern "C" fn(Context, Object, Object, usize, *const Value, *mut Value) -> Value;

// JSTypedArrayType
const FLOAT32: c_int = 7;
const BIG_UINT64: c_int = 12;

unsafe extern "C" {
    fn JSContextGroupCreate() -> *mut c_void;
    fn JSContextGroupRelease(group: *mut c_void);
    fn JSGlobalContextCreateInGroup(group: *mut c_void, class: *mut c_void) -> Context;
    fn JSGlobalContextRelease(ctx: Context);
    fn JSContextGetGlobalObject(ctx: Context) -> Object;
    fn JSEvaluateScript(
        ctx: Context,
        script: Str,
        this: Object,
        url: Str,
        line: c_int,
        error: *mut Value,
    ) -> Value;
    fn JSStringCreateWithUTF8CString(text: *const c_char) -> Str;
    fn JSStringRelease(text: Str);
    fn JSStringGetUTF8CString(text: Str, buffer: *mut c_char, size: usize) -> usize;
    fn JSValueToStringCopy(ctx: Context, value: Value, error: *mut Value) -> Str;
    fn JSValueMakeNumber(ctx: Context, number: f64) -> Value;
    fn JSValueMakeUndefined(ctx: Context) -> Value;
    fn JSValueToNumber(ctx: Context, value: Value, error: *mut Value) -> f64;
    fn JSValueToUInt64(ctx: Context, value: Value, error: *mut Value) -> u64;
    fn JSObjectMake(ctx: Context, class: *mut c_void, data: *mut c_void) -> Object;
    fn JSObjectMakeFunctionWithCallback(ctx: Context, name: Str, call: Callback) -> Object;
    fn JSObjectSetProperty(
        ctx: Context,
        object: Object,
        name: Str,
        value: Value,
        attributes: c_uint,
        error: *mut Value,
    );
    fn JSObjectGetProperty(ctx: Context, object: Object, name: Str, error: *mut Value) -> Value;
    fn JSObjectCallAsFunction(
        ctx: Context,
        f: Object,
        this: Object,
        n: usize,
        args: *const Value,
        error: *mut Value,
    ) -> Value;
    fn JSObjectMakeTypedArray(
        ctx: Context,
        kind: c_int,
        length: usize,
        error: *mut Value,
    ) -> Object;
    fn JSObjectGetTypedArrayBytesPtr(ctx: Context, array: Object, error: *mut Value)
    -> *mut c_void;
    fn JSObjectGetTypedArrayLength(ctx: Context, array: Object, error: *mut Value) -> usize;
}

fn string(text: &str) -> Str {
    let text = CString::new(text).unwrap();
    unsafe { JSStringCreateWithUTF8CString(text.as_ptr()) }
}

/// Property names, made once per thread: the C API has no other way to reuse them.
struct Names(Vec<(Str, Vec<Str>)>);
thread_local!(static NAMES: Names = Names(
    world::SHAPE.iter().map(|(part, fields)| (string(part), fields.iter().map(|f| string(f)).collect())).collect()
));

unsafe fn array<T: Copy>(ctx: Context, kind: c_int, items: &[T]) -> Value {
    unsafe {
        let array = JSObjectMakeTypedArray(ctx, kind, items.len(), null_mut());
        let bytes = JSObjectGetTypedArrayBytesPtr(ctx, array, null_mut());
        slice::from_raw_parts_mut(bytes.cast::<T>(), items.len()).copy_from_slice(items);
        array
    }
}
/// The view is valid until the engine next runs or collects; the callers below only read it.
unsafe fn view<'a, T>(ctx: Context, array: Value) -> &'a [T] {
    unsafe {
        let array = array.cast_mut();
        let bytes = JSObjectGetTypedArrayBytesPtr(ctx, array, null_mut());
        slice::from_raw_parts(
            bytes.cast::<T>(),
            JSObjectGetTypedArrayLength(ctx, array, null_mut()),
        )
    }
}

extern "C" fn query(
    ctx: Context,
    _: Object,
    _: Object,
    _: usize,
    _: *const Value,
    _: *mut Value,
) -> Value {
    unsafe { array(ctx, BIG_UINT64, &world::query()) }
}
extern "C" fn read_transforms(
    ctx: Context,
    _: Object,
    _: Object,
    _: usize,
    args: *const Value,
    _: *mut Value,
) -> Value {
    unsafe { array(ctx, FLOAT32, &world::read_all(view(ctx, *args))) }
}
extern "C" fn write_transforms(
    ctx: Context,
    _: Object,
    _: Object,
    _: usize,
    args: *const Value,
    _: *mut Value,
) -> Value {
    unsafe {
        world::write_all(view(ctx, *args), view(ctx, *args.add(1)));
        JSValueMakeUndefined(ctx)
    }
}
extern "C" fn get_transform(
    ctx: Context,
    _: Object,
    _: Object,
    _: usize,
    args: *const Value,
    error: *mut Value,
) -> Value {
    unsafe {
        let mut values = world::read(JSValueToUInt64(ctx, *args, error)).into_iter();
        let whole = JSObjectMake(ctx, null_mut(), null_mut());
        NAMES.with(|names| {
            for (part, fields) in &names.0 {
                let object = JSObjectMake(ctx, null_mut(), null_mut());
                for (&field, value) in fields.iter().zip(&mut values) {
                    JSObjectSetProperty(
                        ctx,
                        object,
                        field,
                        JSValueMakeNumber(ctx, value.into()),
                        0,
                        error,
                    );
                }
                JSObjectSetProperty(ctx, whole, *part, object, 0, error);
            }
        });
        whole
    }
}
extern "C" fn set_transform(
    ctx: Context,
    _: Object,
    _: Object,
    _: usize,
    args: *const Value,
    error: *mut Value,
) -> Value {
    unsafe {
        let mut transform = [0.0; 10];
        let mut slots = transform.iter_mut();
        NAMES.with(|names| {
            for (part, fields) in &names.0 {
                let object =
                    JSObjectGetProperty(ctx, (*args.add(1)).cast_mut(), *part, error).cast_mut();
                for (&field, slot) in fields.iter().zip(&mut slots) {
                    *slot =
                        JSValueToNumber(ctx, JSObjectGetProperty(ctx, object, field, error), error)
                            as f32;
                }
            }
        });
        world::write(JSValueToUInt64(ctx, *args, error), transform);
        JSValueMakeUndefined(ctx)
    }
}

/// One context in its own VM, so nothing compiled is shared between instances.
pub struct Jsc {
    group: *mut c_void,
    ctx: Context,
}

impl Jsc {
    pub fn create() -> Self {
        const FUNCTIONS: [(&str, Callback); 5] = [
            ("query", query),
            ("readTransforms", read_transforms),
            ("writeTransforms", write_transforms),
            ("getTransform", get_transform),
            ("setTransform", set_transform),
        ];
        unsafe {
            let group = JSContextGroupCreate();
            let ctx = JSGlobalContextCreateInGroup(group, null_mut());
            for (name, call) in FUNCTIONS {
                let name = string(name);
                let function = JSObjectMakeFunctionWithCallback(ctx, name, call);
                JSObjectSetProperty(
                    ctx,
                    JSContextGetGlobalObject(ctx),
                    name,
                    function,
                    0,
                    null_mut(),
                );
                JSStringRelease(name);
            }
            Self { group, ctx }
        }
    }

    fn check(&self, error: Value) {
        if !error.is_null() {
            let mut buffer = [0; 1024];
            unsafe {
                let text = JSValueToStringCopy(self.ctx, error, null_mut());
                let size = JSStringGetUTF8CString(text, buffer.as_mut_ptr().cast(), buffer.len());
                panic!("{}", String::from_utf8_lossy(&buffer[..size]));
            }
        }
    }
}

impl Drop for Jsc {
    fn drop(&mut self) {
        unsafe {
            JSGlobalContextRelease(self.ctx);
            JSContextGroupRelease(self.group);
        }
    }
}

impl Js for Jsc {
    fn eval(&mut self, source: &str) {
        let mut error = null();
        unsafe {
            let source = string(source);
            JSEvaluateScript(self.ctx, source, null_mut(), null_mut(), 1, &mut error);
            JSStringRelease(source);
        }
        self.check(error);
    }
    fn call(&mut self, function: &str, dt: f64) {
        let mut error = null();
        unsafe {
            let name = string(function);
            let callee = JSObjectGetProperty(
                self.ctx,
                JSContextGetGlobalObject(self.ctx),
                name,
                &mut error,
            );
            JSStringRelease(name);
            let args = [JSValueMakeNumber(self.ctx, dt)];
            JSObjectCallAsFunction(
                self.ctx,
                callee.cast_mut(),
                null_mut(),
                1,
                args.as_ptr(),
                &mut error,
            );
        }
        self.check(error);
    }
}
