//! JNI is confined to this file. The algorithms use ordinary Rust values and
//! keep no references to Java objects, activities or device state.
mod action;
mod gesture;
mod home;
mod import;
mod lookback;
mod math;
mod policy;
mod preferences;
mod query;
mod schedule;
mod search;
mod stored;
mod usage;
mod wallpaper;
mod wellbeing;

use jni::{
    JNIEnv,
    errors::{Error, JniError, Result},
    objects::{
        JByteArray, JCharArray, JDoubleArray, JFloatArray, JIntArray, JLongArray, JObject, JString,
    },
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

// UTF-16 ranges can be used directly on the original Kotlin string, even
// when a label contains a lone surrogate or embedded NUL.
fn chars(env: &JNIEnv, input: &JCharArray) -> Result<Vec<u16>> {
    let mut values = vec![0; env.get_array_length(input)? as usize];
    env.get_char_array_region(input, 0, &mut values)?;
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

fn coordinates(env: &JNIEnv, data: &JDoubleArray, size: i32) -> Result<Vec<f64>> {
    if !(0..=env.get_array_length(data)?).contains(&size) {
        return Err(invalid_size());
    }
    let mut values = vec![0.0; size as usize];
    env.get_double_array_region(data, 0, &mut values)?;
    Ok(values)
}

// Touch input and gesture recognition

native!(gesture(env, data: JDoubleArray<'j>, size: i32) -> i32 {
    let points = coordinates(env, &data, size)?;
    Ok(gesture::recognize(&points).map_or(0, |c| c as i32))
});

native!(compactStroke(env, data: JDoubleArray<'j>, size: i32) -> i32 {
    let mut points = coordinates(env, &data, size)?;
    let kept = gesture::compact(&mut points).ok_or_else(invalid_size)?;
    env.set_double_array_region(&data, 0, &points[..kept])?;
    Ok(kept as i32)
});

native!(strokeMove(
    _env, start_x: f32, start_y: f32, anchor_x: f32, anchor_y: f32, x: f32, y: f32,
    threshold: f32, started: jboolean
) -> i32 {
    Ok(gesture::stroke_move([start_x, start_y], [anchor_x, anchor_y], [x, y], threshold, started != 0) as i32)
});

native!(swipe(_env, dx: f32, dy: f32, vx: f32, vy: f32, slop: f32, distance: f32, velocity: f32) -> i32 {
    Ok(policy::swipe(dx, dy, vx, vy, slop, distance, velocity))
});

native!(pullThreshold(_env, before: f32, distance: f32, threshold: f32, released: jboolean) -> jboolean {
    Ok(home::pull_threshold(before, distance, threshold, released != 0).into())
});

native!(pastSlop(_env, dx: f32, dy: f32, slop: f32) -> jboolean {
    Ok(home::past_slop(dx, dy, slop).into())
});

native!(remainingHold(_env, seen: i64, timeout: i64) -> i64 {
    Ok(home::remaining_hold(seen, timeout))
});

// Search and result ordering

native!(ranks(env, labels: JIntArray<'j>, query: JIntArray<'j>) -> JIntArray<'j> {
    let ranks = search::ranks(&ints(env, &labels)?, &ints(env, &query)?, false);
    int_array(env, &ranks)
});

native!(settingMatch(env, labels: JIntArray<'j>, query: JIntArray<'j>) -> i32 {
    Ok(search::setting(&ints(env, &labels)?, &ints(env, &query)?))
});

native!(contactMatches(env, ranks: JIntArray<'j>, order: JIntArray<'j>, limit: i32) -> JIntArray<'j> {
    let matches = search::contacts(&ints(env, &ranks)?, &ints(env, &order)?, limit).ok_or_else(invalid_size)?;
    int_array(env, &matches)
});

native!(shortcutMatches(
    env, ranks: JIntArray<'j>, order: JIntArray<'j>, multi: jboolean, limit: i32
) -> JIntArray<'j> {
    let matches = search::shortcuts(&ints(env, &ranks)?, &ints(env, &order)?, multi != 0, limit)
        .ok_or_else(invalid_size)?;
    int_array(env, &matches)
});

native!(usageOrder(env, weights: JLongArray<'j>) -> JIntArray<'j> {
    let order = search::usage_order(&longs(env, &weights, None)?);
    int_array(env, &order)
});

native!(searchHint(_env, new_install: jboolean, opens: i32, limit: i32) -> i32 {
    Ok(home::search_hint(new_install != 0, opens, limit))
});

// Omnibox, conversions and web shortcuts

native!(queryPlan(env, text: JString<'j>, unicode_spaces: jboolean, web: jboolean) -> JIntArray<'j> {
    let fields = query::plan(&string(env, &text)?, unicode_spaces != 0, web != 0);
    int_array(env, &fields)
});

native!(queryAllowed(
    env, text: JString<'j>, unicode_spaces: jboolean, enabled: jboolean, screen_reader: jboolean
) -> jboolean {
    Ok(query::auto_launch(&string(env, &text)?, unicode_spaces != 0, enabled != 0, screen_reader != 0).into())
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

native!(currencyCodes(env) -> JString<'j> {
    env.new_string(math::CURRENCY_CODES)
});

native!(rateFields(
    env, text: JCharArray<'j>, xml: jboolean, unicode_digits: jboolean, unicode_spaces: jboolean
) -> JIntArray<'j> {
    let fields = query::rates(&chars(env, &text)?, xml != 0, unicode_digits != 0, unicode_spaces != 0);
    int_array(env, &fields)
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

native!(durationText(env, seconds: i32) -> JString<'j> {
    env.new_string(action::duration_text(seconds))
});

native!(historyLines(env, text: JCharArray<'j>) -> JIntArray<'j> {
    let fields = query::history(&chars(env, &text)?);
    int_array(env, &fields)
});

native!(historyPush(env, rows: JCharArray<'j>, ends: JIntArray<'j>, limit: i32) -> JIntArray<'j> {
    let fields = query::history_push(&chars(env, &rows)?, &ints(env, &ends)?, limit);
    int_array(env, &fields)
});

native!(webScheme(env, text: JString<'j>, new_input: jboolean, digit_after_colon: jboolean) -> i32 {
    Ok(query::web_scheme(&string(env, &text)?, new_input != 0, digit_after_colon != 0))
});

native!(webTarget(env, handler: JString<'j>, focus: jboolean) -> i32 {
    Ok(query::web_target(&string(env, &handler)?, focus != 0))
});

// Schedules and focus

native!(windows(env, text: JString<'j>) -> JIntArray<'j> {
    let windows = schedule::parse(&string(env, &text)?);
    int_array(env, &windows)
});

native!(focus(env, windows: JIntArray<'j>, day: i32, minute: i32) -> JIntArray<'j> {
    let ends = schedule::focus(&ints(env, &windows)?, day, minute);
    int_array(env, &ends)
});

native!(focusRun(env, text: JString<'j>, day: i32, minute: i32, pause: jboolean) -> i32 {
    Ok(schedule::stored_run(&string(env, &text)?, day, minute, pause != 0))
});

native!(focusTimer(_env, end: i64, now: i64) -> i32 {
    Ok(schedule::timer(end, now))
});

native!(focusDeadline(_env, now: i64, minutes: i32) -> i64 {
    Ok(schedule::deadline(now, minutes))
});

native!(focusRow(_env, active: jboolean, scheduled: jboolean, windows: jboolean) -> i32 {
    Ok(wellbeing::focus_row(active != 0, scheduled != 0, windows != 0))
});

native!(sunlight(env, lat: f64, lng: f64, day: i32, offset: i32) -> JIntArray<'j> {
    int_array(env, &schedule::sunlight(lat, lng, day, offset))
});

// Launch, app menu and grayscale

native!(launch(_env, allowed: jboolean, gated: jboolean, pause: jboolean, over: jboolean) -> i32 {
    Ok(policy::launch(allowed != 0, gated != 0, pause != 0, over != 0))
});

native!(menu(
    _env, personal: jboolean, private: jboolean, hidden: jboolean, home: jboolean,
    gated: jboolean, uninstallable: jboolean
) -> i32 {
    Ok(policy::menu(personal != 0, private != 0, hidden != 0, home != 0, gated != 0, uninstallable != 0))
});

native!(grayscale(_env, desired: jboolean, applied: jboolean, suppressed: jboolean, grey: jboolean) -> i32 {
    Ok(policy::grayscale(desired != 0, applied != 0, suppressed != 0, grey != 0))
});

native!(grayscaleWanted(
    _env, manual: jboolean, focus: jboolean, active: jboolean, limit: jboolean,
    over: jboolean, app: jboolean
) -> jboolean {
    Ok(wellbeing::grayscale_wanted(manual != 0, focus != 0, active != 0, limit != 0, over != 0, app != 0).into())
});

native!(grayscaleRow(_env, granted: jboolean, manual: jboolean, focus: jboolean, limit: jboolean) -> i32 {
    Ok(wellbeing::grayscale_row(granted != 0, manual != 0, focus != 0, limit != 0))
});

native!(pauseTick(_env, elapsed: i64, seconds: i32, next: jboolean) -> i32 {
    Ok(wellbeing::pause_tick(elapsed, seconds, next != 0))
});

native!(packageRanges(env, csv: JCharArray<'j>) -> JIntArray<'j> {
    int_array(env, &wellbeing::package_ranges(&chars(env, &csv)?))
});

// Screen time

native!(sessions(env, start: i64, records: JLongArray<'j>, size: i32) -> JLongArray<'j> {
    let spans = usage::sessions(start, &longs(env, &records, Some(size))?);
    long_array(env, &spans)
});

native!(totals(env, start: i64, records: JLongArray<'j>, size: i32) -> JLongArray<'j> {
    let totals = usage::totals(start, &longs(env, &records, Some(size))?);
    long_array(env, &totals)
});

native!(compactHistory(env, records: JLongArray<'j>, size: i32) -> i32 {
    let mut batch = longs(env, &records, Some(size))?;
    let states = lookback::compact(&mut batch).ok_or_else(invalid_size)?;
    env.set_long_array_region(&records, 0, states)?;
    Ok(states.len() as i32)
});

native!(weeklyDays(
    env, current: JLongArray<'j>, previous: JLongArray<'j>, packages: i32, today: f64
) -> JLongArray<'j> {
    match wellbeing::weekly_days(&longs(env, &current, None)?, &longs(env, &previous, None)?, packages, today) {
        Some(review) => long_array(env, &review),
        None => Ok(JLongArray::default()),
    }
});

native!(staleReading(_env, now: i64, updated: i64, usage: jboolean, same_day: jboolean) -> jboolean {
    Ok(wellbeing::stale_reading(now, updated, usage != 0, same_day != 0).into())
});

native!(guardianClocks(
    _env, day: i64, created_wall: i64, created_elapsed: i64, last_wall: i64,
    now: i64, elapsed: i64
) -> jboolean {
    Ok(wellbeing::guardian_clocks(day, created_wall, created_elapsed, last_wall, now, elapsed).into())
});

native!(spokenTime(env, millis: i64, home: jboolean) -> JLongArray<'j> {
    long_array(env, &wellbeing::spoken_time(millis, home != 0))
});

native!(graphColumn(_env, x: f32, width: i32, padding: f32, count: i32) -> i32 {
    Ok(wellbeing::graph_column(x, width, padding, count))
});

// Import and stored entries

native!(scan(env, bytes: JByteArray<'j>) -> i32 {
    Ok(import::scan(&env.convert_byte_array(&bytes)?))
});

native!(preferences(env, names: JByteArray<'j>, metadata: JLongArray<'j>) -> JIntArray<'j> {
    let plans = preferences::validate(&env.convert_byte_array(&names)?, &longs(env, &metadata, None)?)
        .ok_or_else(invalid_size)?;
    int_array(env, &plans)
});

native!(csvPairs(env, raw: JCharArray<'j>, separator: u16, trim: jboolean) -> JIntArray<'j> {
    int_array(env, &preferences::pairs(&chars(env, &raw)?, separator, trim != 0))
});

native!(storedNumbers(env, text: JCharArray<'j>, limits: jboolean) -> JIntArray<'j> {
    int_array(env, &stored::numbers(&chars(env, &text)?, limits != 0))
});

native!(storedLetters(env, text: JCharArray<'j>) -> JIntArray<'j> {
    int_array(env, &stored::letters(&chars(env, &text)?))
});

native!(widgetIds(env, text: JCharArray<'j>) -> JIntArray<'j> {
    int_array(env, &stored::widget_ids(&chars(env, &text)?))
});

// Quiet notifications

native!(quiet(
    env, category: JString<'j>, ongoing: jboolean, clearable: jboolean,
    summary: jboolean, media: jboolean
) -> jboolean {
    Ok(policy::quiet(&string(env, &category)?, ongoing != 0, clearable != 0, summary != 0, media != 0).into())
});

native!(posted(
    _env, pass: jboolean, until: i64, now: i64, mark: jboolean, dismissed: i64, posted: i64
) -> i32 {
    Ok(policy::posted(pass != 0, until, now, mark != 0, dismissed, posted))
});

native!(snoozeLive(_env, at: i64, now: i64, lifetime: i64) -> jboolean {
    Ok(policy::snooze_live(at, now, lifetime).into())
});

native!(keptSnoozes(env, records: JLongArray<'j>, now: i64, lifetime: i64) -> JIntArray<'j> {
    let order = policy::kept_snoozes(&longs(env, &records, None)?, now, lifetime).ok_or_else(invalid_size)?;
    int_array(env, &order)
});

native!(waiting(env, records: JLongArray<'j>) -> JIntArray<'j> {
    let order = policy::waiting(&longs(env, &records, None)?).ok_or_else(invalid_size)?;
    int_array(env, &order)
});

// App lists, profiles and picker

native!(appRows(
    env, flags: JIntArray<'j>, installed: JLongArray<'j>, regular: jboolean, hidden: jboolean,
    private: jboolean, locked: jboolean, now: i64, window: i64
) -> JIntArray<'j> {
    let policy = home::Visibility {
        regular: regular != 0, hidden: hidden != 0, private: private != 0, locked: locked != 0,
    };
    let mut rows = ints(env, &flags)?;
    home::app_rows(&mut rows, &longs(env, &installed, None)?, policy, now, window)
        .ok_or_else(invalid_size)?;
    int_array(env, &rows)
});

native!(profileQuery(_env, known: jboolean, private: jboolean, quiet: jboolean) -> i32 {
    Ok(home::profile_query(known != 0, private != 0, quiet != 0))
});

native!(privateEntry(
    _env, locked: jboolean, hidden: jboolean, empty: jboolean, search: jboolean, term: i32,
    word: i32, prefix: jboolean
) -> jboolean {
    Ok(home::private_entry(locked != 0, hidden != 0, empty != 0, search != 0, term, word, prefix != 0).into())
});

native!(drawerOrder(
    env, kinds: JIntArray<'j>, header: jboolean, padding: jboolean, first: jboolean
) -> JIntArray<'j> {
    let order = home::drawer_order(&ints(env, &kinds)?, header != 0, padding != 0, first != 0);
    int_array(env, &order)
});

native!(pickerIndex(env, matches: JIntArray<'j>, activity: jboolean, user: jboolean) -> i32 {
    Ok(home::picker_index(&ints(env, &matches)?, activity != 0, user != 0))
});

native!(pickerKeyboard(_env, exploration: jboolean, auto_show: jboolean, hardware: jboolean) -> i32 {
    Ok(home::picker_keyboard(exploration != 0, auto_show != 0, hardware != 0))
});

// Home and widget setup

native!(renderSlots(env, occupied: JIntArray<'j>, locked: jboolean) -> JIntArray<'j> {
    let mut rows = ints(env, &occupied)?;
    home::render_slots(&mut rows, locked != 0);
    int_array(env, &rows)
});

native!(fitSlots(env, rows: JIntArray<'j>, capacity: i32) -> JIntArray<'j> {
    let mut rows = ints(env, &rows)?;
    home::fit_slots(&mut rows, capacity);
    int_array(env, &rows)
});

native!(topPadding(_env, bottom: i32, top: i32, gap: i32) -> i32 {
    Ok(home::top_padding(bottom, top, gap))
});

native!(fittingSlots(_env, height: i32, row: i32) -> i32 {
    Ok(home::fitting(height, row))
});

native!(widgetRoom(_env, height: i32, row: i32, rows: i32) -> i32 {
    Ok(home::widget_room(height, row, rows))
});

native!(widgetFits(_env, saved: i32, measured: jboolean, room: i32, height: i32) -> jboolean {
    Ok(home::widget_fits(saved, (measured != 0).then_some(room), height).into())
});

native!(widgetStart(_env, op: jboolean, result: jboolean) -> jboolean {
    Ok(home::widget_start(op != 0, result != 0).into())
});

native!(widgetResult(_env, stage: i32, success: jboolean, checked: jboolean, present: jboolean) -> i32 {
    Ok(home::widget_result(stage, success != 0, (checked != 0).then_some(present != 0)))
});

native!(widgetTarget(_env, saved: jboolean, id: i32, index: i32) -> i32 {
    Ok(home::widget_target((saved != 0).then_some(id), index))
});

native!(replaceWidget(env, ids: JIntArray<'j>, old_id: i32, new_id: i32) -> JIntArray<'j> {
    let mut ids = ints(env, &ids)?;
    if !home::replace_widget(&mut ids, old_id, new_id) {
        return Ok(JIntArray::default());
    }
    int_array(env, &ids)
});

native!(orphanIds(
    env, host: JIntArray<'j>, saved: JIntArray<'j>, protect: jboolean, pending: i32
) -> JIntArray<'j> {
    let mut host = ints(env, &host)?;
    home::orphan_ids(&mut host, &ints(env, &saved)?, (protect != 0).then_some(pending));
    int_array(env, &host)
});

// Accessibility and hardware input

native!(accessibilityActions(env, left: jboolean, right: jboolean) -> JIntArray<'j> {
    int_array(env, &home::accessibility_actions(left != 0, right != 0))
});

native!(accessibleSwipe(_env, enabled: jboolean, opens: jboolean, configured: jboolean) -> jboolean {
    Ok(home::accessible_swipe(enabled != 0, opens != 0, configured != 0).into())
});

native!(homeKey(_env, menu: jboolean, alphanumeric: jboolean, modifier: jboolean) -> i32 {
    Ok(home::home_key(menu != 0, alphanumeric != 0, modifier != 0))
});

native!(lockService(
    _env, enabled: jboolean, bound: jboolean, connected: jboolean,
    explained: jboolean, admin: jboolean
) -> i32 {
    Ok(home::lock_service(enabled != 0, bound != 0, connected != 0, explained != 0, admin != 0))
});

// Display, weather and wallpaper

native!(einkBrand(env, brand: JString<'j>, maker: JString<'j>) -> i32 {
    Ok(home::eink_brand(&string(env, &brand)?, &string(env, &maker)?))
});

native!(nightChange(_env, old: i32, new: i32, follows: jboolean) -> jboolean {
    Ok(home::night_change(old, new, follows != 0).into())
});

native!(visibleLabel(env, points: JIntArray<'j>) -> jboolean {
    Ok(home::visible_label(&ints(env, &points)?).into())
});

native!(nearestStep(env, stored: f32, steps: JFloatArray<'j>) -> i32 {
    let mut values = vec![0.0; env.get_array_length(&steps)? as usize];
    env.get_float_array_region(&steps, 0, &mut values)?;
    Ok(home::nearest_step(stored, &values))
});

native!(effectiveScale(_env, system: f32, step: f32, minimum: f32) -> f32 {
    Ok(home::effective_scale(system, step, minimum))
});

native!(weatherLevel(_env, age: i64) -> i32 {
    Ok(wellbeing::weather_level(age))
});

native!(weatherCoordinate(env, decimal: JString<'j>) -> JString<'j> {
    let coordinate = wellbeing::weather_coordinate(&string(env, &decimal)?).ok_or_else(invalid_size)?;
    env.new_string(coordinate)
});

native!(sample(_env, src_w: i32, src_h: i32, width: i32, height: i32, budget: i64) -> i32 {
    Ok(wallpaper::sample(src_w, src_h, width, height, budget))
});
