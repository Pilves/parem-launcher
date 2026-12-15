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
    Env, EnvUnowned,
    errors::{Error, Result, ThrowRuntimeExAndDefault},
    objects::{
        JByteArray, JDoubleArray, JIntArray, JLongArray, JObject, JPrimitiveArray, JString,
        TypeArray,
    },
};

// Every entry point belongs to the one Kotlin object NativeCore. with_env
// catches panics before they cross JNI and propagates errors as exceptions.
macro_rules! native {
    ($name:ident($env:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty $body:block) => {
        #[allow(non_snake_case)] // JNI names mirror Kotlin, including usageOrder.
        #[unsafe(export_name = concat!("Java_com_parem_launcher_helper_NativeCore_", stringify!($name)))]
        pub extern "system" fn $name<'j>(
            mut jni: EnvUnowned<'j>, _: JObject<'j>, $($arg: $ty),*
        ) -> $ret {
            jni.with_env(|$env| -> Result<_> { $body }).resolve::<ThrowRuntimeExAndDefault>()
        }
    };
}

fn read<T: TypeArray + Default>(env: &Env, input: &JPrimitiveArray<T>) -> Result<Vec<T>> {
    let mut values = vec![T::default(); input.len(env)?];
    input.get_region(env, 0, &mut values)?;
    Ok(values)
}

// Event buffers grow geometrically. Copy only their populated prefix into
// Rust, without first allocating a second LongArray on the Android heap.
fn events(env: &Env, input: &JLongArray, size: i32) -> Result<Vec<i64>> {
    let len = usize::try_from(size).map_err(|_| Error::IndexOutOfBounds)?;
    if len > input.len(env)? {
        return Err(Error::IndexOutOfBounds);
    }
    let mut records = vec![0; len];
    input.get_region(env, 0, &mut records)?;
    Ok(records)
}

fn array<'j, T: TypeArray>(env: &mut Env<'j>, values: &[T]) -> Result<JPrimitiveArray<'j, T>> {
    let output = JPrimitiveArray::new(env, values.len())?;
    output.set_region(env, 0, values)?;
    Ok(output)
}

native!(gesture(env, coordinates: JDoubleArray<'j>) -> i32 {
    Ok(gesture::recognize(&read(env, &coordinates)?).map_or(0, |c| c as i32))
});

native!(numeric(env, input: JString<'j>, unicode_spaces: bool) -> i32 {
    Ok(math::classify(&input.try_to_string(env)?, unicode_spaces) as i32)
});

native!(evaluate(env, input: JString<'j>) -> f64 {
    Ok(math::evaluate(&input.try_to_string(env)?).unwrap_or(f64::NAN))
});

native!(number(env, text: JString<'j>) -> f64 {
    Ok(math::number(&text.try_to_string(env)?).unwrap_or(f64::NAN))
});

native!(units(env, amount: f64, from: JString<'j>, to: JString<'j>, result: JDoubleArray<'j>) -> JString<'j> {
    let Some((value, symbol)) = math::convert(amount, &from.try_to_string(env)?, &to.try_to_string(env)?) else {
        return Ok(JString::default());
    };
    result.set_region(env, 0, &[value])?;
    JString::from_str(env, symbol)
});

native!(currency(_env, amount: f64, from: f64, to: f64) -> f64 {
    Ok(math::currency(amount, from, to))
});

native!(action(env, text: JString<'j>, today: i32, now: i32) -> JIntArray<'j> {
    match action::parse(&text.try_to_string(env)?, today, now) {
        Some(fields) => array(env, &fields),
        None => Ok(JIntArray::default()),
    }
});

native!(prefix(env, text: JString<'j>) -> bool {
    Ok(action::is_prefix(&text.try_to_string(env)?))
});

native!(windows(env, text: JString<'j>) -> JIntArray<'j> {
    let windows = schedule::parse(&text.try_to_string(env)?);
    array(env, &windows)
});

native!(focus(env, windows: JIntArray<'j>, day: i32, minute: i32) -> JIntArray<'j> {
    let ends = schedule::focus(&read(env, &windows)?, day, minute);
    array(env, &ends)
});

native!(sunlight(env, lat: f64, lng: f64, day: i32, offset: i32) -> JIntArray<'j> {
    array(env, &schedule::sunlight(lat, lng, day, offset))
});

native!(sessions(env, start: i64, records: JLongArray<'j>, size: i32) -> JLongArray<'j> {
    let spans = usage::sessions(start, &events(env, &records, size)?);
    array(env, &spans)
});

native!(weekly(env, current: JLongArray<'j>, previous: JLongArray<'j>, days: i32, fraction: f64) -> JLongArray<'j> {
    match usage::weekly(&read(env, &current)?, &read(env, &previous)?, days, fraction) {
        Some(review) => array(env, &review),
        None => Ok(JLongArray::default()),
    }
});

native!(totals(env, start: i64, records: JLongArray<'j>, size: i32) -> JLongArray<'j> {
    let totals = usage::totals(start, &events(env, &records, size)?);
    array(env, &totals)
});

native!(ranks(env, labels: JIntArray<'j>, query: JIntArray<'j>, settings: bool) -> JIntArray<'j> {
    let ranks = search::ranks(&read(env, &labels)?, &read(env, &query)?, settings);
    array(env, &ranks)
});

native!(usageOrder(env, weights: JLongArray<'j>) -> JIntArray<'j> {
    let order = search::usage_order(&read(env, &weights)?);
    array(env, &order)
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

native!(grayscale(_env, desired: bool, applied: bool, suppressed: bool, grey: bool) -> i32 {
    Ok(policy::grayscale(desired, applied, suppressed, grey))
});

native!(menu(_env, personal: bool, private: bool, hidden: bool, home: bool, gated: bool, uninstallable: bool) -> i32 {
    Ok(policy::menu(personal, private, hidden, home, gated, uninstallable))
});

native!(launch(_env, allowed: bool, gated: bool, pause: bool, over: bool) -> i32 {
    Ok(policy::launch(allowed, gated, pause, over))
});

native!(quiet(_env, exempt: bool, ongoing: bool, clearable: bool, summary: bool, media: bool) -> bool {
    Ok(policy::quiet(exempt, ongoing, clearable, summary, media))
});

native!(posted(_env, pass: bool, until: i64, now: i64, mark: bool, dismissed: i64, posted: i64) -> i32 {
    Ok(policy::posted(pass, until, now, mark, dismissed, posted))
});

native!(lookup(env, records: JLongArray<'j>, size: i32) -> JLongArray<'j> {
    let states = lookback::lookup(&events(env, &records, size)?);
    array(env, &states)
});
