//! Daily wallpaper, ported from WallpaperUtils and WallpaperWorker. The
//! image decodes in the launcher's own process, so it is size-bounded first.
use super::{Job, http, jobs, store::Prefs, theme};
use crate::{Obj, Result, wallpaper};
use jni::{JNIEnv, objects::JObject};
use serde_json::Value;
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};

/// Switching the daily job off and on again still invalidates any
/// outstanding photo from the previous settings.
static REVISION: AtomicU64 = AtomicU64::new(0);

pub(super) fn invalidate() {
    REVISION.fetch_add(1, Ordering::Relaxed);
}

pub(super) fn revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

const LIST_URL: &str = "https://pilves.github.io/parem-launcher/wallpapers.json";
const DEFAULT_DARK: &str =
    "https://images.unsplash.com/photo-1512551980832-13df02babc9e?w=2000&q=99";
const DEFAULT_LIGHT: &str =
    "https://images.unsplash.com/photo-1515549832467-8783363e19b6?w=2000&q=99";
const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_LIST_BYTES: usize = 1024 * 1024;
// 64 MB as ARGB_8888; daily wallpapers decode at about 6 million pixels.
const MAX_DECODE_PIXELS: i64 = 4096 * 4096;
const FLAG_SYSTEM: i32 = 1;
const FLAG_LOCK: i32 = 2;

fn backup(dark: bool) -> &'static str {
    if dark { DEFAULT_DARK } else { DEFAULT_LIGHT }
}

/// The first ten days follow a fixed sequence, then the calendar date.
fn list_key(days_since_first_open: i64, month: i32, day: i32) -> String {
    if days_since_first_open < 10 {
        format!("0_{days_since_first_open}")
    } else {
        format!("{month}_{day}")
    }
}

/// The day's entry may be an object or a string holding one, as
/// JSONObject.getString allowed. A blank entry (1_30 dark is one), an
/// unexpected host or any unreadable list falls back to the fixed image.
fn pick(list: Option<&str>, key: &str, dark: bool) -> String {
    let url = (|| {
        let json: Value = serde_json::from_str(list?).ok()?;
        let entry = json.get(key)?;
        let parsed;
        let entry = match entry {
            Value::String(text) => {
                parsed = serde_json::from_str::<Value>(text).ok()?;
                &parsed
            }
            other => other,
        };
        let url = entry.get(if dark { "dark" } else { "light" })?.as_str()?;
        http::image_host(url).then(|| url.to_owned())
    })();
    url.unwrap_or_else(|| backup(dark).to_owned())
}

/// Calendar days between two dates, counted on dates, in the phone's zone.
fn epoch_day(env: &mut JNIEnv, millis: i64) -> Result<i64> {
    env.with_local_frame(8, |env| {
        let instant = env
            .call_static_method(
                "java/time/Instant",
                "ofEpochMilli",
                "(J)Ljava/time/Instant;",
                &[millis.into()],
            )?
            .l()?;
        let zone = env
            .call_static_method(
                "java/time/ZoneId",
                "systemDefault",
                "()Ljava/time/ZoneId;",
                &[],
            )?
            .l()?;
        let zoned = env
            .call_method(
                &instant,
                "atZone",
                "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;",
                &[(&zone).into()],
            )?
            .l()?;
        let date = env
            .call_method(&zoned, "toLocalDate", "()Ljava/time/LocalDate;", &[])?
            .l()?;
        env.call_method(&date, "toEpochDay", "()J", &[])?.j()
    })
}

fn todays_url(env: &mut JNIEnv, dark: bool, first_open: i64, active: &impl Fn() -> bool) -> String {
    let key = theme::now(env).and_then(|now| {
        let first = epoch_day(env, first_open)?;
        Ok(list_key(now.epoch_day - first, now.month, now.day))
    });
    http::clear(env);
    let Ok(key) = key else {
        return backup(dark).to_owned();
    };
    let list = http::text_while(env, LIST_URL, MAX_LIST_BYTES, 15_000, active);
    pick(list.as_deref(), &key, dark)
}

fn manager<'j>(env: &mut JNIEnv<'j>, context: &Obj) -> Result<Obj<'j>> {
    env.call_static_method(
        "android/app/WallpaperManager",
        "getInstance",
        "(Landroid/content/Context;)Landroid/app/WallpaperManager;",
        &[context.into()],
    )?
    .l()
}

/// Two calls, not FLAG_SYSTEM or FLAG_LOCK: a combined call leaves no
/// lock-specific wallpaper, so the lock screen would share the home one.
fn set_both(
    env: &mut JNIEnv,
    context: &Obj,
    bitmap: &Obj,
    current: impl Fn(&mut JNIEnv) -> Result<bool>,
) -> Result<bool> {
    // A user-requested plain wallpaper must win even if an old job had
    // already started a Binder call. Only background writers take this lock.
    static WRITING: Mutex<()> = Mutex::new(());
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let manager = manager(env, context)?;
    for flag in [FLAG_SYSTEM, FLAG_LOCK] {
        if !current(env)? {
            return Ok(false);
        }
        env.call_method(
            &manager,
            "setBitmap",
            "(Landroid/graphics/Bitmap;Landroid/graphics/Rect;ZI)I",
            &[
                bitmap.into(),
                (&JObject::null()).into(),
                false.into(),
                flag.into(),
            ],
        )?;
    }
    Ok(true)
}

fn argb_config<'j>(env: &mut JNIEnv<'j>) -> Result<Obj<'j>> {
    env.get_static_field(
        "android/graphics/Bitmap$Config",
        "ARGB_8888",
        "Landroid/graphics/Bitmap$Config;",
    )?
    .l()
}

fn create_bitmap<'j>(env: &mut JNIEnv<'j>, width: i32, height: i32) -> Result<Obj<'j>> {
    let config = argb_config(env)?;
    env.call_static_method(
        "android/graphics/Bitmap",
        "createBitmap",
        "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
        &[width.into(), height.into(), (&config).into()],
    )?
    .l()
}

fn recycle(env: &mut JNIEnv, bitmap: &Obj) {
    http::clear(env);
    let _ = env.call_method(bitmap, "recycle", "()V", &[]);
    http::clear(env);
}

#[derive(Clone, Copy)]
pub(super) enum Plain {
    /// Explicit long-press action. Daily wallpaper has just been turned off.
    Remove,
    /// Temporary background while waiting for the next daily photo.
    Theme(bool),
}

impl Plain {
    fn permitted(self, current: bool, automatic: impl FnOnce() -> Result<bool>) -> Result<bool> {
        Ok(current && (matches!(self, Self::Remove) || automatic()?))
    }
}

/// A plain black or white wallpaper on home and lock screen. Errors are ignored, as in Kotlin.
pub(super) fn set_plain(env: &mut JNIEnv, context: &Obj, action: Plain, requested: u64) {
    let dark = !matches!(action, Plain::Theme(false));
    let _ = env.with_local_frame(8, |env| -> Result {
        let bitmap = create_bitmap(env, 2, 2)?;
        let color = if dark { 0xFF00_0000_u32 as i32 } else { -1 };
        let result = env
            .call_method(&bitmap, "eraseColor", "(I)V", &[color.into()])
            .and_then(|_| {
                set_both(env, context, &bitmap, |env| {
                    action.permitted(revision() == requested, || {
                        Ok(
                            Prefs::open(env, context)?.boolean(env, "DAILY_WALLPAPER", false)?
                                && is_default_home(env, context)?
                                && revision() == requested,
                        )
                    })
                })
            });
        recycle(env, &bitmap);
        result.map(|_| ())
    });
    http::clear(env);
}

fn screen_size(env: &mut JNIEnv, context: &Obj, sdk: i32) -> Result<(i32, i32)> {
    env.with_local_frame(8, |env| {
        let name = env.new_string("window")?;
        let windows = env
            .call_method(
                context,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[(&name).into()],
            )?
            .l()?;
        if sdk >= 30 {
            let metrics = env
                .call_method(
                    &windows,
                    "getCurrentWindowMetrics",
                    "()Landroid/view/WindowMetrics;",
                    &[],
                )?
                .l()?;
            let bounds = env
                .call_method(&metrics, "getBounds", "()Landroid/graphics/Rect;", &[])?
                .l()?;
            let w = env.call_method(&bounds, "width", "()I", &[])?.i()?;
            let h = env.call_method(&bounds, "height", "()I", &[])?.i()?;
            Ok((w, h))
        } else {
            let display = env
                .call_method(
                    &windows,
                    "getDefaultDisplay",
                    "()Landroid/view/Display;",
                    &[],
                )?
                .l()?;
            let point = env.new_object("android/graphics/Point", "()V", &[])?;
            env.call_method(
                &display,
                "getRealSize",
                "(Landroid/graphics/Point;)V",
                &[(&point).into()],
            )?;
            Ok((
                env.get_field(&point, "x", "I")?.i()?,
                env.get_field(&point, "y", "I")?.i()?,
            ))
        }
    })
}

/// Phones keep portrait: a landscape screen there would crop the wrong way.
fn locked_landscape(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    env.with_local_frame(4, |env| {
        let resources = env
            .call_method(
                context,
                "getResources",
                "()Landroid/content/res/Resources;",
                &[],
            )?
            .l()?;
        let config = env
            .call_method(
                &resources,
                "getConfiguration",
                "()Landroid/content/res/Configuration;",
                &[],
            )?
            .l()?;
        let landscape = env.get_field(&config, "orientation", "I")?.i()? == 2;
        // Kotlin's values-sw600dp turned lock_portrait off.
        let phone = env.get_field(&config, "smallestScreenWidthDp", "I")?.i()? < 600;
        Ok(landscape && phone)
    })
}

/// Downloads, decodes sampled down, centre-crops to the screen and sets both
/// wallpapers. False on any failure, which the job retries.
fn set_from_url(
    env: &mut JNIEnv,
    context: &Obj,
    url: &str,
    sdk: i32,
    active: &impl Fn() -> bool,
    current: &impl Fn(&mut JNIEnv) -> Result<bool>,
) -> bool {
    let done = env.with_local_frame(16, |env| -> Result<bool> {
        if locked_landscape(env, context)? {
            return Ok(false);
        }
        let (width, height) = screen_size(env, context, sdk)?;
        let Some((bytes, size)) = http::fetch(env, url, MAX_IMAGE_BYTES, 15_000, active) else {
            return Ok(false);
        };
        // Home may have changed during the download. Check before decoding
        // millions of pixels, and again in set_both before each system write.
        if !current(env)? {
            return Ok(false);
        }
        let options = env.new_object("android/graphics/BitmapFactory$Options", "()V", &[])?;
        env.set_field(&options, "inJustDecodeBounds", "Z", true.into())?;
        let decode = |env: &mut JNIEnv<'_>| -> Result<()> {
            env.call_static_method(
                "android/graphics/BitmapFactory",
                "decodeByteArray",
                "([BIILandroid/graphics/BitmapFactory$Options;)Landroid/graphics/Bitmap;",
                &[(&bytes).into(), 0.into(), size.into(), (&options).into()],
            )?;
            Ok(())
        };
        decode(env)?;
        if !active() {
            return Ok(false);
        }
        let source_w = env.get_field(&options, "outWidth", "I")?.i()?;
        let source_h = env.get_field(&options, "outHeight", "I")?.i()?;
        let sample = wallpaper::sample(source_w, source_h, width, height, MAX_DECODE_PIXELS);
        env.set_field(&options, "inSampleSize", "I", sample.into())?;
        env.set_field(&options, "inJustDecodeBounds", "Z", false.into())?;
        let original = env
            .call_static_method(
                "android/graphics/BitmapFactory",
                "decodeByteArray",
                "([BIILandroid/graphics/BitmapFactory$Options;)Landroid/graphics/Bitmap;",
                &[(&bytes).into(), 0.into(), size.into(), (&options).into()],
            )?
            .l()?;
        env.delete_local_ref(bytes)?;
        if original.is_null() {
            return Ok(false);
        }
        if !active() {
            recycle(env, &original);
            return Ok(false);
        }
        // Freed before the two encodes, which only read the screen-sized copy.
        let scaled = crop(env, &original, width, height);
        recycle(env, &original);
        let scaled = scaled?;
        let set = set_both(env, context, &scaled, current);
        recycle(env, &scaled);
        set
    });
    // Covers OutOfMemoryError too: this update fails, not the launcher.
    http::clear(env);
    done.unwrap_or(false)
}

fn crop<'j>(env: &mut JNIEnv<'j>, original: &Obj, width: i32, height: i32) -> Result<Obj<'j>> {
    let background = create_bitmap(env, width, height)?;
    let source_w = env.call_method(original, "getWidth", "()I", &[])?.i()? as f32;
    let source_h = env.call_method(original, "getHeight", "()I", &[])?.i()? as f32;
    let height_scale = height as f32 / source_h;
    let width_scale = width as f32 / source_w;
    let scale = height_scale.max(width_scale);
    let (x, y) = if height_scale > width_scale {
        ((width as f32 - source_w * height_scale) / 2.0, 0.0)
    } else {
        (0.0, (height as f32 - source_h * width_scale) / 2.0)
    };
    let canvas = env.new_object(
        "android/graphics/Canvas",
        "(Landroid/graphics/Bitmap;)V",
        &[(&background).into()],
    )?;
    let matrix = env.new_object("android/graphics/Matrix", "()V", &[])?;
    env.call_method(&matrix, "postTranslate", "(FF)Z", &[x.into(), y.into()])?;
    env.call_method(&matrix, "preScale", "(FF)Z", &[scale.into(), scale.into()])?;
    let paint = env.new_object("android/graphics/Paint", "()V", &[])?;
    env.call_method(&paint, "setFilterBitmap", "(Z)V", &[true.into()])?;
    env.call_method(
        &canvas,
        "drawBitmap",
        "(Landroid/graphics/Bitmap;Landroid/graphics/Matrix;Landroid/graphics/Paint;)V",
        &[original.into(), (&matrix).into(), (&paint).into()],
    )?;
    Ok(background)
}

/// Whether Parem is the phone's Home app.
pub(crate) fn is_default_home(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    env.with_local_frame(8, |env| {
        let action = env.new_string("android.intent.action.MAIN")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[(&action).into()],
        )?;
        let category = env.new_string("android.intent.category.HOME")?;
        env.call_method(
            &intent,
            "addCategory",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[(&category).into()],
        )?;
        let pm = env
            .call_method(
                context,
                "getPackageManager",
                "()Landroid/content/pm/PackageManager;",
                &[],
            )?
            .l()?;
        let info = env
            .call_method(
                &pm,
                "resolveActivity",
                "(Landroid/content/Intent;I)Landroid/content/pm/ResolveInfo;",
                &[(&intent).into(), 0.into()],
            )?
            .l()?;
        if info.is_null() {
            return Ok(false);
        }
        let activity = env
            .get_field(&info, "activityInfo", "Landroid/content/pm/ActivityInfo;")?
            .l()?;
        if activity.is_null() {
            return Ok(false);
        }
        let home = env
            .get_field(&activity, "packageName", "Ljava/lang/String;")?
            .l()?;
        let home = crate::bridge::to_string(env, &home)?;
        let own = env
            .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(crate::bridge::to_string(env, &own)? == home)
    })
}

/// What the wallpaper job asks for next.
pub(crate) enum Outcome {
    Done,
    Retry,
}

/// WallpaperWorker.doWork, without the attempt count, which the job keeps.
pub(super) fn run(
    env: &mut JNIEnv,
    context: &Obj,
    prefs: &Prefs,
    sdk: i32,
    token: u64,
) -> Result<Outcome> {
    let requested = revision();
    // No Binder or preference lookups in the stream loop. Check the live
    // policy separately before expensive stages and system writes.
    let active = || requested == revision() && jobs::current(Job::Wallpaper, token);
    let current = |env: &mut JNIEnv| -> Result<bool> {
        if !active() {
            return Ok(false);
        }
        Ok(prefs.boolean(env, "DAILY_WALLPAPER", false)?
            && is_default_home(env, context)?
            && active())
    };
    if !current(env)? {
        return Ok(Outcome::Done);
    }
    let dark = match prefs.int(env, "APP_THEME", theme::DARK)? {
        theme::DARK => true,
        theme::LIGHT => false,
        _ => super::system_dark(env, context)?,
    };
    let first_open = prefs.long(env, "FIRST_OPEN_TIME", 0)?;
    let url = todays_url(env, dark, first_open, &active);
    if !current(env)? || prefs.string(env, "DAILY_WALLPAPER_URL", "")? == url {
        return Ok(Outcome::Done);
    }
    let updated = set_from_url(env, context, &url, sdk, &active, &current);
    if !current(env)? {
        return Ok(Outcome::Done);
    }
    if updated {
        prefs.put_string(env, "DAILY_WALLPAPER_URL", &url)?;
        return Ok(Outcome::Done);
    }
    Ok(Outcome::Retry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_current_explicit_removal_can_bypass_the_home_check() {
        for action in [Plain::Remove, Plain::Theme(true), Plain::Theme(false)] {
            assert!(!action.permitted(false, || panic!("stale request")).unwrap());
            assert!(action.permitted(true, || Ok(true)).unwrap());
        }
        assert!(
            Plain::Remove
                .permitted(true, || panic!("explicit action"))
                .unwrap()
        );
        assert!(!Plain::Theme(false).permitted(true, || Ok(false)).unwrap());
        assert!(!Plain::Theme(true).permitted(true, || Ok(false)).unwrap());
    }

    #[test]
    fn turning_wallpaper_off_and_on_invalidates_outstanding_work() {
        let old = revision();
        invalidate();
        let off = revision();
        invalidate();
        assert_ne!(old, revision());
        assert_ne!(off, revision());
    }

    #[test]
    fn list_keys_follow_first_days_then_the_date() {
        assert_eq!(list_key(0, 6, 21), "0_0");
        assert_eq!(list_key(9, 6, 21), "0_9");
        assert_eq!(list_key(10, 6, 21), "6_21");
        assert_eq!(list_key(-2, 1, 30), "0_-2");
    }

    #[test]
    fn entries_fall_back_to_the_fixed_images() {
        let list = r#"{"6_21":{"light":"https://images.unsplash.com/l.jpg","dark":"https://images.pexels.com/d.jpg"},
            "1_30":{"light":"https://images.unsplash.com/l2.jpg","dark":" "},
            "0_1":"{\"dark\":\"https://images.unsplash.com/nested.jpg\"}",
            "0_2":{"light":"https://example.test/l.jpg","dark":"http://images.unsplash.com/d.jpg"}}"#;
        assert_eq!(
            pick(Some(list), "6_21", false),
            "https://images.unsplash.com/l.jpg"
        );
        assert_eq!(
            pick(Some(list), "6_21", true),
            "https://images.pexels.com/d.jpg"
        );
        assert_eq!(pick(Some(list), "1_30", true), DEFAULT_DARK);
        assert_eq!(
            pick(Some(list), "0_1", true),
            "https://images.unsplash.com/nested.jpg"
        );
        assert_eq!(pick(Some(list), "0_2", false), DEFAULT_LIGHT);
        assert_eq!(pick(Some(list), "0_2", true), DEFAULT_DARK);
        assert_eq!(pick(Some(list), "0_1", false), DEFAULT_LIGHT);
        assert_eq!(pick(Some(list), "2_2", false), DEFAULT_LIGHT);
        assert_eq!(pick(Some("not json"), "6_21", true), DEFAULT_DARK);
        assert_eq!(pick(None, "6_21", false), DEFAULT_LIGHT);
    }
}
