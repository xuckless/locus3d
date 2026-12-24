//! Values between JavaScript and the types of `script.wit`, and the table of the functions that take them.

use v8::{Local, PinScope};

use super::host::{Host, wit};

/// The error to throw.
type Js<'s, T> = Result<T, Local<'s, v8::Value>>;
type Args<'s> = v8::FunctionCallbackArguments<'s>;
type Native = for<'s, 'i> fn(&mut PinScope<'s, 'i>, &Args<'s>) -> Js<'s, Local<'s, v8::Value>>;

macro_rules! imports {
    ($($interface:ident { $($function:ident($($argument:ident),*))* })*) => {
        /// Every import of `script.wit`: its interface, its name and how JavaScript calls it.
        /// `every_wit_function_has_a_row` fails when one is missing.
        pub const IMPORTS: &[(&str, &str, Native)] = &[$($(
            (stringify!($interface), stringify!($function), |scope, _args| {
                let mut _places = 0..;
                $(let $argument = FromJs::from_js(scope, _args.get(_places.next().expect("endless")))?;)*
                let host = scope.get_slot_mut::<Host>().expect("set at the start");
                let result = wit::$interface::Host::$function(host, $($argument),*);
                result.told(scope)
            }),
        )*)*];
    };
}

imports! {
    entities {
        query(with, without)
        get(entity, component)
        set(entity, component, value)
        add(entity, components)
        remove(entity, components)
        spawn(components, parent)
        despawn(entity)
        place(entity)
        read_transforms(entities)
        write_transforms(entities, values)
    }
    input {
        is(name, moment)
        pointer()
        value(action)
        use_context(name, active)
        rumble(strong, weak, seconds)
    }
    physics {
        get_velocity(entity)
        set_velocity(entity, velocity)
        push(entity, impulse)
        cast(from, direction, reach, ignore)
    }
    animation {
        animate(entity, parameters)
    }
    effects {
        burst(file, at, direction)
    }
    sounds {
        play(file, at, sound)
        set_volume(bus, volume)
    }
    signals {
        emit(entity, signal, data)
    }
    words {
        translate(key, values)
        use_language(name)
    }
    saves {
        save_game(name, about)
        load_game(name)
        delete_game(name)
        saved_games()
    }
    minds {
        ask(entity, question)
    }
    logging {
        log(level, text)
    }
}

/// What a host function gives back: a value, or an error to throw.
trait Told {
    fn told<'s>(self, scope: &PinScope<'s, '_>) -> Js<'s, Local<'s, v8::Value>>;
}
impl<T: ToJs> Told for Result<T, String> {
    fn told<'s>(self, scope: &PinScope<'s, '_>) -> Js<'s, Local<'s, v8::Value>> {
        match self {
            Ok(value) => Ok(value.to_js(scope)),
            Err(text) => Err(v8::Exception::error(scope, string(scope, &text))),
        }
    }
}
impl Told for () {
    fn told<'s>(self, scope: &PinScope<'s, '_>) -> Js<'s, Local<'s, v8::Value>> {
        Ok(self.to_js(scope))
    }
}

pub fn string<'s>(scope: &PinScope<'s, '_>, text: &str) -> Local<'s, v8::String> {
    v8::String::new(scope, text).expect("shorter than V8's limit of 512 MiB")
}

/// For names, which V8 looks up faster this way.
pub fn name<'s>(scope: &PinScope<'s, '_>, text: &str) -> Local<'s, v8::String> {
    v8::String::new_from_utf8(scope, text.as_bytes(), v8::NewStringType::Internalized)
        .expect("a name is short")
}

fn expected<'s>(
    scope: &PinScope<'s, '_>,
    what: &str,
    given: Local<'s, v8::Value>,
) -> Local<'s, v8::Value> {
    let given = given.to_rust_string_lossy(scope);
    v8::Exception::type_error(
        scope,
        string(scope, &format!("expected {what}, not {given}")),
    )
}

trait FromJs: Sized {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self>;
}

impl FromJs for u64 {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        /// Up to here every whole number is a JavaScript number.
        const MOST: f64 = 9_007_199_254_740_991.0;
        let number = Local::<v8::Number>::try_from(value).map(|number| number.value());
        match number {
            Ok(id) if (0.0..=MOST).contains(&id) && id.fract() == 0.0 => Ok(id as Self),
            _ => Err(expected(scope, "an entity's id", value)),
        }
    }
}
impl FromJs for f32 {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        let number = Local::<v8::Number>::try_from(value);
        (number.map(|number| number.value() as Self))
            .map_err(|_| expected(scope, "a number", value))
    }
}
impl FromJs for bool {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        let given = Local::<v8::Boolean>::try_from(value);
        (given.map(|given| given.is_true())).map_err(|_| expected(scope, "true or false", value))
    }
}
impl FromJs for String {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        match value.is_string() {
            true => Ok(value.to_rust_string_lossy(scope)),
            false => Err(expected(scope, "text", value)),
        }
    }
}
impl<T: FromJs> FromJs for Option<T> {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        match value.is_null_or_undefined() {
            true => Ok(None),
            false => T::from_js(scope, value).map(Some),
        }
    }
}

fn list<'s, T: FromJs>(
    scope: &PinScope<'s, '_>,
    value: Local<'s, v8::Value>,
    what: &str,
) -> Js<'s, Vec<T>> {
    let list = Local::<v8::Array>::try_from(value).map_err(|_| expected(scope, what, value))?;
    (0..list.length())
        .map(|index| {
            // Only a getter that throws gives nothing, and arrays of plain values have none.
            let item = list.get_index(scope, index);
            T::from_js(scope, item.ok_or_else(|| expected(scope, what, value))?)
        })
        .collect()
}
impl FromJs for Vec<u64> {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        list(scope, value, "a list of ids")
    }
}
impl FromJs for Vec<String> {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        list(scope, value, "a list of names")
    }
}
impl FromJs for (String, f32) {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        // Always a pair: `locus.js` makes them.
        let part = |index| {
            Local::<v8::Object>::try_from(value)
                .ok()?
                .get_index(scope, index)
        };
        let part = |index| part(index).ok_or_else(|| expected(scope, "a name and a number", value));
        Ok((
            FromJs::from_js(scope, part(0)?)?,
            FromJs::from_js(scope, part(1)?)?,
        ))
    }
}
impl FromJs for Vec<(String, f32)> {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        list(scope, value, "names with numbers")
    }
}
impl FromJs for Vec<f32> {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        let array = Local::<v8::Float32Array>::try_from(value)
            .map_err(|_| expected(scope, "a Float32Array", value))?;
        let mut numbers = vec![0.0; array.length()];
        array.copy_contents(bytemuck::cast_slice_mut(&mut numbers));
        Ok(numbers)
    }
}
impl FromJs for (f32, f32, f32) {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        const WHAT: &str = "a vector such as [0, 1, 0]";
        match list(scope, value, WHAT)?[..] {
            [x, y, z] => Ok((x, y, z)),
            _ => Err(expected(scope, WHAT, value)),
        }
    }
}
impl FromJs for wit::physics::Velocity {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        let given = Local::<v8::Object>::try_from(value);
        let field = |field: &str| {
            let given = given.ok();
            let part = given.and_then(|given| given.get(scope, name(scope, field).into()));
            FromJs::from_js(scope, part.unwrap_or(value))
        };
        Ok(Self {
            linear: field("linear")?,
            angular: field("angular")?,
        })
    }
}
/// The value in a table of names; `locus.js` gives no other.
fn one_of<'s, T: Copy>(
    scope: &PinScope<'s, '_>,
    value: Local<'s, v8::Value>,
    table: [(&str, T); 3],
) -> Js<'s, T> {
    let given = value.to_rust_string_lossy(scope);
    (table
        .iter()
        .find(|(name, _)| *name == given)
        .map(|row| row.1))
    .ok_or_else(|| expected(scope, &table.map(|row| row.0).join(" or "), value))
}
impl FromJs for wit::input::Moment {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        let table = [
            ("down", Self::Down),
            ("pressed", Self::Pressed),
            ("released", Self::Released),
        ];
        one_of(scope, value, table)
    }
}
impl FromJs for wit::logging::Level {
    fn from_js<'s>(scope: &PinScope<'s, '_>, value: Local<'s, v8::Value>) -> Js<'s, Self> {
        let table = [
            ("info", Self::Info),
            ("warn", Self::Warn),
            ("error", Self::Error),
        ];
        one_of(scope, value, table)
    }
}

pub trait ToJs {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value>;
}

impl ToJs for () {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        v8::undefined(scope).into()
    }
}
impl ToJs for bool {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        v8::Boolean::new(scope, self).into()
    }
}
impl ToJs for u64 {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        v8::Number::new(scope, self as f64).into()
    }
}
impl ToJs for f32 {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        v8::Number::new(scope, self.into()).into()
    }
}
impl ToJs for String {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        string(scope, &self).into()
    }
}
impl<T: ToJs> ToJs for Option<T> {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        match self {
            Some(value) => value.to_js(scope),
            None => ().to_js(scope),
        }
    }
}
impl<const N: usize> ToJs for [f32; N] {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        v8::Array::new_with_elements(scope, &self.map(|item| item.to_js(scope))).into()
    }
}
impl ToJs for (f32, f32) {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        <[f32; 2]>::from(self).to_js(scope)
    }
}
impl ToJs for (f32, f32, f32) {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        <[f32; 3]>::from(self).to_js(scope)
    }
}
impl ToJs for Vec<u64> {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        let items: Vec<_> = self.into_iter().map(|item| item.to_js(scope)).collect();
        v8::Array::new_with_elements(scope, &items).into()
    }
}
/// Handed over without a copy.
impl ToJs for Vec<f32> {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        struct Owned(Vec<f32>);
        impl AsMut<[u8]> for Owned {
            fn as_mut(&mut self) -> &mut [u8] {
                bytemuck::cast_slice_mut(&mut self.0)
            }
        }
        let length = self.len();
        let store = v8::ArrayBuffer::new_backing_store_from_bytes(Box::new(Owned(self)));
        let buffer = v8::ArrayBuffer::with_backing_store(scope, &store.make_shared());
        let array = v8::Float32Array::new(scope, buffer, 0, length);
        array.expect("fits its buffer").into()
    }
}

fn object<'s, const N: usize>(
    scope: &PinScope<'s, '_>,
    fields: [(&str, Local<'s, v8::Value>); N],
) -> Local<'s, v8::Value> {
    let object = v8::Object::new(scope);
    for (field, value) in fields {
        object.set(scope, name(scope, field).into(), value);
    }
    object.into()
}
impl ToJs for wit::physics::Velocity {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        let fields = [
            ("linear", self.linear.to_js(scope)),
            ("angular", self.angular.to_js(scope)),
        ];
        object(scope, fields)
    }
}
impl ToJs for wit::physics::Hit {
    fn to_js<'s>(self, scope: &PinScope<'s, '_>) -> Local<'s, v8::Value> {
        let fields = [
            ("entity", self.entity.to_js(scope)),
            ("point", self.point.to_js(scope)),
            ("normal", self.normal.to_js(scope)),
            ("distance", self.distance.to_js(scope)),
        ];
        object(scope, fields)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use wit_parser::Resolve;

    #[test]
    fn every_wit_function_has_a_row() {
        let mut resolve = Resolve::default();
        resolve.push_file("src/script/script.wit").unwrap();
        let interfaces = resolve.interfaces.iter().map(|(_, interface)| interface);
        let declared: BTreeSet<_> = interfaces
            .flat_map(|interface| {
                let functions = interface.functions.keys();
                functions.map(|name| (interface.name.clone().unwrap(), name.replace('-', "_")))
            })
            .collect();
        let bound: BTreeSet<_> = (super::IMPORTS.iter())
            .map(|(interface, name, _)| ((*interface).to_owned(), (*name).to_owned()))
            .collect();
        assert_eq!(bound, declared);
    }
}
