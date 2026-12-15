//! JNI is confined to this file. The algorithms use ordinary Rust values and
//! keep no references to Java objects, activities or device state.
mod action;
mod gesture;
mod import;
mod lookback;
mod math;
mod policy;
mod schedule;
mod search;
mod usage;
mod wallpaper;

use jni::{
    JNIEnv,
    errors::{Error, JniError, Result},
    objects::{JByteArray, JDoubleArray, JIntArray, JLongArray, JObject, JString},
    strings::JavaStr,
    sys::jboolean,
};
use std::panic::{AssertUnwindSafe, catch_unwind};

// Keep a pending exception (e.g. OutOfMemoryError). Otherwise report the
// failed call to Kotlin. Never let a Rust panic unwind across the JNI boundary.
fn dispatch<'j, R: Default>(
    mut env: JNIEnv<'j>,
    method: &str,
    call: impl FnOnce(&mut JNIEnv<'j>) -> Result<R>,
) -> R {
    let reason = match catch_unwind(AssertUnwindSafe(|| call(&mut env))) {
        Ok(Ok(value)) => return value,
        Ok(Err(err)) => err.to_string(),
        Err(_) => "Rust panic".to_owned(),
    };
    if matches!(env.exception_check(), Ok(false)) {
        let _ = env.throw_new(
            "java/lang/RuntimeException",
            format!("NativeCore.{method}: {reason}"),
        );
    }
    R::default()
}

macro_rules! native {
    ($name:ident($env:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty $body:block) => {
        #[allow(non_snake_case)] // JNI names mirror Kotlin, including usageOrder.
        #[unsafe(export_name = concat!("Java_com_parem_launcher_helper_NativeCore_", stringify!($name)))]
        pub extern "system" fn $name<'j>(
            jni: JNIEnv<'j>, _: JObject<'j>, $($arg: $ty),*
        ) -> $ret {
            dispatch(jni, stringify!($name), |$env| $body)
        }
    };
}

fn string(env: &JNIEnv, input: &JString) -> Result<String> {
    Ok(JavaStr::from_env(env, input)?.into())
}

fn ints(env: &JNIEnv, input: &JIntArray) -> Result<Vec<i32>> {
    let mut values = vec![0; env.get_array_length(input)? as usize];
    env.get_int_array_region(input, 0, &mut values)?;
    Ok(values)
}

fn invalid_size() -> Error {
    Error::JniCall(JniError::InvalidArguments)
}

// Event buffers grow geometrically. Copy only their populated prefix into
// Rust, without first allocating a second LongArray on the Android heap.
fn longs(env: &JNIEnv, input: &JLongArray, size: Option<i32>) -> Result<Vec<i64>> {
    let capacity = env.get_array_length(input)?;
    let len = size.unwrap_or(capacity);
    if !(0..=capacity).contains(&len) {
        return Err(invalid_size());
    }
    let mut values = vec![0; len as usize];
    env.get_long_array_region(input, 0, &mut values)?;
    Ok(values)
}

fn int_array<'j>(env: &JNIEnv<'j>, values: &[i32]) -> Result<JIntArray<'j>> {
    let output = env.new_int_array(values.len().try_into().map_err(|_| invalid_size())?)?;
    env.set_int_array_region(&output, 0, values)?;
    Ok(output)
}

fn long_array<'j>(env: &JNIEnv<'j>, values: &[i64]) -> Result<JLongArray<'j>> {
    let output = env.new_long_array(values.len().try_into().map_err(|_| invalid_size())?)?;
    env.set_long_array_region(&output, 0, values)?;
    Ok(output)
}

native!(gesture(env, coordinates: JDoubleArray<'j>) -> i32 {
    let mut points = vec![0.0; env.get_array_length(&coordinates)? as usize];
    env.get_double_array_region(&coordinates, 0, &mut points)?;
    Ok(gesture::recognize(&points).map_or(0, |c| c as i32))
});

native!(numeric(env, input: JString<'j>, unicode_spaces: jboolean) -> i32 {
    Ok(math::classify(&string(env, &input)?, unicode_spaces != 0) as i32)
});

native!(evaluate(env, input: JString<'j>) -> f64 {
    Ok(math::evaluate(&string(env, &input)?).unwrap_or(f64::NAN))
});

native!(number(env, text: JString<'j>) -> f64 {
    Ok(math::number(&string(env, &text)?).unwrap_or(f64::NAN))
});

native!(units(env, amount: f64, from: JString<'j>, to: JString<'j>, result: JDoubleArray<'j>) -> JString<'j> {
    let Some((value, symbol)) = math::convert(amount, &string(env, &from)?, &string(env, &to)?) else {
        return Ok(JString::default());
    };
    env.set_double_array_region(&result, 0, &[value])?;
    env.new_string(symbol)
});

native!(currency(_env, amount: f64, from: f64, to: f64) -> f64 {
    Ok(math::currency(amount, from, to))
});

native!(action(env, text: JString<'j>, today: i32, now: i32) -> JIntArray<'j> {
    match action::parse(&string(env, &text)?, today, now) {
        Some(fields) => int_array(env, &fields),
        None => Ok(JIntArray::default()),
    }
});

native!(prefix(env, text: JString<'j>) -> jboolean {
    Ok(action::is_prefix(&string(env, &text)?).into())
});

native!(windows(env, text: JString<'j>) -> JIntArray<'j> {
    let windows = schedule::parse(&string(env, &text)?);
    int_array(env, &windows)
});

native!(focus(env, windows: JIntArray<'j>, day: i32, minute: i32) -> JIntArray<'j> {
    let ends = schedule::focus(&ints(env, &windows)?, day, minute);
    int_array(env, &ends)
});

native!(sunlight(env, lat: f64, lng: f64, day: i32, offset: i32) -> JIntArray<'j> {
    int_array(env, &schedule::sunlight(lat, lng, day, offset))
});

native!(sessions(env, start: i64, records: JLongArray<'j>, size: i32) -> JLongArray<'j> {
    let spans = usage::sessions(start, &longs(env, &records, Some(size))?);
    long_array(env, &spans)
});

native!(weekly(env, current: JLongArray<'j>, previous: JLongArray<'j>, days: i32, fraction: f64) -> JLongArray<'j> {
    match usage::weekly(&longs(env, &current, None)?, &longs(env, &previous, None)?, days, fraction) {
        Some(review) => long_array(env, &review),
        None => Ok(JLongArray::default()),
    }
});

native!(totals(env, start: i64, records: JLongArray<'j>, size: i32) -> JLongArray<'j> {
    let totals = usage::totals(start, &longs(env, &records, Some(size))?);
    long_array(env, &totals)
});

native!(ranks(env, labels: JIntArray<'j>, query: JIntArray<'j>, settings: jboolean) -> JIntArray<'j> {
    let ranks = search::ranks(&ints(env, &labels)?, &ints(env, &query)?, settings != 0);
    int_array(env, &ranks)
});

native!(usageOrder(env, weights: JLongArray<'j>) -> JIntArray<'j> {
    let order = search::usage_order(&longs(env, &weights, None)?);
    int_array(env, &order)
});

native!(scan(env, bytes: JByteArray<'j>) -> i32 {
    Ok(import::scan(&env.convert_byte_array(&bytes)?))
});

native!(sample(_env, src_w: i32, src_h: i32, width: i32, height: i32, budget: i64) -> i32 {
    Ok(wallpaper::sample(src_w, src_h, width, height, budget))
});

native!(swipe(_env, dx: f32, dy: f32, vx: f32, vy: f32, slop: f32, distance: f32, velocity: f32) -> i32 {
    Ok(policy::swipe(dx, dy, vx, vy, slop, distance, velocity))
});

native!(grayscale(_env, desired: jboolean, applied: jboolean, suppressed: jboolean, grey: jboolean) -> i32 {
    Ok(policy::grayscale(desired != 0, applied != 0, suppressed != 0, grey != 0))
});

native!(menu(_env, personal: jboolean, private: jboolean, hidden: jboolean, home: jboolean, gated: jboolean, uninstallable: jboolean) -> i32 {
    Ok(policy::menu(personal != 0, private != 0, hidden != 0, home != 0, gated != 0, uninstallable != 0))
});

native!(launch(_env, allowed: jboolean, gated: jboolean, pause: jboolean, over: jboolean) -> i32 {
    Ok(policy::launch(allowed != 0, gated != 0, pause != 0, over != 0))
});

native!(quiet(_env, exempt: jboolean, ongoing: jboolean, clearable: jboolean, summary: jboolean, media: jboolean) -> jboolean {
    Ok(policy::quiet(exempt != 0, ongoing != 0, clearable != 0, summary != 0, media != 0).into())
});

native!(posted(_env, pass: jboolean, until: i64, now: i64, mark: jboolean, dismissed: i64, posted: i64) -> i32 {
    Ok(policy::posted(pass != 0, until, now, mark != 0, dismissed, posted))
});

native!(compactHistory(env, records: JLongArray<'j>, size: i32) -> i32 {
    let mut batch = longs(env, &records, Some(size))?;
    let states = lookback::compact(&mut batch).ok_or_else(invalid_size)?;
    env.set_long_array_region(&records, 0, states)?;
    Ok(states.len() as i32)
});
