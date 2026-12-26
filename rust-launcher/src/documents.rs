//! Settings export and import, and the custom font file: the document
//! picker flows from AppInfoSettingsCard and AppearanceSettingsCard.
mod font;
mod settings;

use crate::{Obj, Page, Result, Ui, services, sheet::Row};
use jni::objects::{GlobalRef, JByteArray};

const IMPORT_REQUEST: i32 = 5000;
const FONT_REQUEST: i32 = 5001;
const RESULT_OK: i32 = -1;
// Many file providers report fonts as octet-stream.
const FONT_TYPES: &[&str] = &[
    "font/*",
    "application/x-font-ttf",
    "application/x-font-otf",
    "application/vnd.ms-opentype",
    "application/octet-stream",
];

#[derive(Default)]
pub(crate) struct State {
    /// The loaded custom font and the file stamp it was loaded from.
    font: Option<(i64, Option<GlobalRef>)>,
}

/// The picked font when the Font setting is Custom and its file loads.
pub(crate) fn font(ui: &mut Ui) -> Result<Option<GlobalRef>> {
    if choice(ui) != font::CUSTOM {
        return Ok(None);
    }
    let stamp = font::stamp(ui.env, ui.activity)?;
    if let Some((loaded, face)) = &ui.state.documents.font
        && *loaded == stamp
    {
        return Ok(face.clone());
    }
    let face = if stamp == 0 {
        None
    } else {
        font::load_current(ui.env, ui.activity)?
    };
    ui.state.documents.font = Some((stamp, face.clone()));
    Ok(face)
}

/// Prefs.fontChoice: before 6.3 there was only the Bold switch, whose "on" is Regular.
fn choice(ui: &Ui) -> i32 {
    ui.int("FONT_CHOICE", i32::from(ui.boolean("BOLD_FONT", false)))
}

/// Custom can be stored without a usable file (an import or transfer carries
/// the number, not the file); the activity then draws Light, so settings say Light.
fn in_effect(ui: &mut Ui) -> Result<i32> {
    let choice = choice(ui);
    Ok(if choice == font::CUSTOM && font(ui)?.is_none() {
        0
    } else {
        choice
    })
}

const FONT_LABELS: [(i32, &str); 5] = [
    (0, "font_light"),
    (1, "font_regular"),
    (2, "font_condensed"),
    (3, "font_serif"),
    (4, "font_monospace"),
];

/// The Appearance font row's value.
pub(crate) fn font_summary(ui: &mut Ui) -> Result<String> {
    let current = in_effect(ui)?;
    let key = FONT_LABELS
        .iter()
        .find(|(choice, _)| *choice == current)
        .map_or(
            if current == font::CUSTOM {
                "font_custom"
            } else {
                "font_light"
            },
            |(_, key)| key,
        );
    Ok(ui.s(key))
}

pub(crate) fn activity_result(ui: &mut Ui, request: i32, result: i32, data: &Obj) -> Result<bool> {
    if request != IMPORT_REQUEST && request != FONT_REQUEST {
        return Ok(false);
    }
    if result != RESULT_OK || data.is_null() {
        return Ok(true);
    }
    let uri = ui
        .env
        .call_method(data, "getData", "()Landroid/net/Uri;", &[])?
        .l()?;
    if uri.is_null() {
        return Ok(true);
    }
    let uri = ui.env.new_global_ref(uri)?;
    if request == IMPORT_REQUEST {
        ui.import_from(uri)?
    } else {
        ui.install_font(uri)?
    }
    Ok(true)
}

/// The whole stream, or None as soon as it runs past `limit` bytes.
fn read_bounded(
    env: &mut jni::JNIEnv,
    context: &Obj,
    uri: &Obj,
    limit: usize,
) -> Result<Option<Vec<u8>>> {
    env.with_local_frame(8, |env| {
        let resolver = env
            .call_method(
                context,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let input = env
            .call_method(
                &resolver,
                "openInputStream",
                "(Landroid/net/Uri;)Ljava/io/InputStream;",
                &[uri.into()],
            )?
            .l()?;
        if input.is_null() {
            return Ok(None);
        }
        with_stream(env, &input, |env| {
            let mut bytes = Vec::new();
            let mut buffer = [0i8; 8192];
            let complete =
                copy_chunks(env, &input, buffer.len() as i32, limit, |env, chunk, n| {
                    env.get_byte_array_region(chunk, 0, &mut buffer[..n])?;
                    bytes.extend(buffer[..n].iter().map(|&b| b as u8));
                    Ok(())
                })?;
            Ok(complete.then_some(bytes))
        })
    })
}

/// A nonempty read buffer must yield bytes or -1. Reject a stalled or
/// oversized provider reply before copying, even if the limit is exhausted.
fn chunk_len(read: i32, capacity: i32, remaining: usize) -> Option<usize> {
    match read {
        -1 => Some(0),
        n if n > 0 && n <= capacity && n as usize <= remaining => Some(n as usize),
        _ => None,
    }
}

/// Keep font data on the Java side. Settings alone need a copy into Rust.
fn copy_chunks<'j>(
    env: &mut jni::JNIEnv<'j>,
    input: &Obj,
    capacity: i32,
    mut remaining: usize,
    mut consume: impl FnMut(&mut jni::JNIEnv<'j>, &JByteArray<'j>, usize) -> Result,
) -> Result<bool> {
    let chunk = env.new_byte_array(capacity)?;
    loop {
        let n = env
            .call_method(input, "read", "([B)I", &[(&chunk).into()])?
            .i()?;
        match chunk_len(n, capacity, remaining) {
            Some(0) => return Ok(true),
            None => return Ok(false),
            Some(count) => {
                consume(env, &chunk, count)?;
                remaining -= count;
            }
        }
    }
}

fn clear(env: &mut jni::JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

/// Close even on an I/O error. Android may defer write errors until close.
fn with_stream<'j, T>(
    env: &mut jni::JNIEnv<'j>,
    stream: &Obj,
    operation: impl FnOnce(&mut jni::JNIEnv<'j>) -> Result<T>,
) -> Result<T> {
    let result = operation(env);
    if result.is_err() {
        clear(env);
    }
    env.call_method(stream, "close", "()V", &[])?;
    result
}

fn write_download(env: &mut jni::JNIEnv, resolver: &Obj, uri: &Obj, text: &str) -> Result {
    let output = env
        .call_method(
            resolver,
            "openOutputStream",
            "(Landroid/net/Uri;)Ljava/io/OutputStream;",
            &[uri.into()],
        )?
        .l()?;
    if output.is_null() {
        return Err(jni::errors::Error::NullPtr("export stream"));
    }
    with_stream(env, &output, |env| {
        let bytes = env.byte_array_from_slice(text.as_bytes())?;
        env.call_method(&output, "write", "([B)V", &[(&bytes).into()])?
            .v()
    })
}

/// Saves parem_settings.json to Downloads through MediaStore.
fn save(env: &mut jni::JNIEnv, context: &Obj, text: &str) -> Result {
    env.with_local_frame(16, |env| {
        let values = env.new_object("android/content/ContentValues", "()V", &[])?;
        for (key, value) in [
            ("_display_name", "parem_settings.json"),
            ("mime_type", "application/json"),
            ("relative_path", "Download"),
        ] {
            let key = env.new_string(key)?;
            let value = env.new_string(value)?;
            env.call_method(
                &values,
                "put",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[(&key).into(), (&value).into()],
            )?;
        }
        let resolver = env
            .call_method(
                context,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let downloads = env
            .get_static_field(
                "android/provider/MediaStore$Downloads",
                "EXTERNAL_CONTENT_URI",
                "Landroid/net/Uri;",
            )?
            .l()?;
        let uri = env
            .call_method(
                &resolver,
                "insert",
                "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
                &[(&downloads).into(), (&values).into()],
            )?
            .l()?;
        if uri.is_null() {
            return Err(jni::errors::Error::NullPtr("export file"));
        }
        if let Err(error) = write_download(env, &resolver, &uri, text) {
            // Only remove this attempt's new row. An older good backup may
            // have exactly the same display name.
            clear(env);
            let null = Obj::null();
            let _ = env.call_method(
                &resolver,
                "delete",
                "(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I",
                &[(&uri).into(), (&null).into(), (&null).into()],
            );
            clear(env);
            return Err(error);
        }
        Ok(())
    })
}

impl<'j> Ui<'_, 'j> {
    pub(crate) fn export_settings(&mut self) -> Result {
        self.background_work(
            |env, context| {
                // Wallpaper and theme jobs write directly to SharedPreferences.
                let saved = crate::prefs::read(env, context)
                    .ok()
                    .and_then(settings::export)
                    .is_some_and(|text| save(env, context, &text).is_ok());
                clear(env);
                Ok(saved)
            },
            |ui, saved| {
                let text = ui.s(if saved {
                    "settings_exported"
                } else {
                    "settings_export_failed_plain"
                });
                ui.toast(&text)
            },
        )
    }

    pub(crate) fn import_settings(&mut self) -> Result {
        let message = self.s("import_settings_confirm");
        let note = self.s("import_settings_note");
        let confirm = self.s("confirm");
        let cancel = self.s("cancel");
        self.sheet(|ui, sheet| {
            sheet.message(ui, &message)?;
            sheet.message(ui, &note)?;
            sheet.row(ui, Row::new(&confirm), |ui| {
                let intent = ui.intent("android.intent.action.OPEN_DOCUMENT")?;
                let openable = ui.js("android.intent.category.OPENABLE")?;
                ui.env.call_method(
                    &intent,
                    "addCategory",
                    "(Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&openable).into()],
                )?;
                let json = ui.js("application/json")?;
                ui.env.call_method(
                    &intent,
                    "setType",
                    "(Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&json).into()],
                )?;
                ui.open_document(&intent, IMPORT_REQUEST)
            })?;
            sheet.row(ui, Row::new(&cancel).dimmed(), |_| Ok(()))?;
            Ok(())
        })
    }

    /// Reads and validates off the main thread, then replaces the settings in
    /// one write. Activity scope: Kotlin wrote the file's settings even when
    /// Settings had closed meanwhile.
    fn import_from(&mut self, uri: GlobalRef) -> Result {
        self.persistent(|ui| {
            ui.background_work(
                move |env, context| {
                    let bytes = read_bounded(env, context, uri.as_obj(), settings::MAX_BYTES);
                    clear(env);
                    let bytes = bytes.ok().flatten().unwrap_or_default();
                    Ok(settings::parse(&bytes).ok_or_else(|| settings::newer(&bytes)))
                },
                |ui, imported| {
                    let imported = match imported {
                        Ok(values) => values,
                        Err(newer) => {
                            let text = ui.s(if newer {
                                "settings_import_newer"
                            } else {
                                "settings_import_failed_plain"
                            });
                            return ui.toast(&text);
                        }
                    };
                    // Mid-session the file must not loosen Focus: ending it early goes through the countdown.
                    let focus = ui.focus_active();
                    // Preserve the latest device state, including the saved
                    // screen colors managed by the grayscale worker.
                    let Ok(current) = crate::prefs::read(ui.env, ui.activity) else {
                        clear(ui.env);
                        let text = ui.s("settings_import_failed_plain");
                        return ui.toast(&text);
                    };
                    let values = settings::merge(current, imported, focus);
                    let old_place = ui.forecast_place();
                    ui.replace_prefs(values)?;
                    if old_place.is_none() || ui.forecast_place() != old_place {
                        ui.reset_weather()?;
                    }
                    services::sync_import(ui)?;
                    let text = ui.s("settings_imported");
                    ui.toast(&text)?;
                    // In place of Kotlin's recreate(): jobs from the new settings, then a fresh screen.
                    let role = ui.home_role();
                    ui.reconcile_home_features(role)?;
                    ui.resume_network()?;
                    ui.refresh()
                },
            )
        })
    }

    /// The Appearance font row.
    pub(crate) fn pick_font(&mut self) -> Result {
        let current = in_effect(self)?;
        let custom = font::stamp(self.env, self.activity)? != 0;
        let title = self.s("font");
        let mut rows: Vec<(i32, String)> = FONT_LABELS
            .iter()
            .map(|(choice, key)| (*choice, self.s(key)))
            .collect();
        if custom {
            rows.push((font::CUSTOM, self.s("font_custom")));
        }
        let choose = self.s("font_choose_file");
        self.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            for (value, label) in rows {
                let sample = ui.s("menu_home_apps");
                let row = sheet.row(
                    ui,
                    Row::new(&label).summary(&sample).choice(current == value),
                    move |ui| {
                        if choice(ui) == value {
                            return Ok(());
                        }
                        ui.set_int("FONT_CHOICE", value)?;
                        ui.refresh()
                    },
                )?;
                let face = if value == font::CUSTOM {
                    font::load_current(ui.env, ui.activity)?
                } else {
                    Some(ui.sample_face(value)?)
                };
                if let Some(face) = face {
                    ui.env.call_method(
                        &row,
                        "setTypeface",
                        "(Landroid/graphics/Typeface;)V",
                        &[face.as_obj().into()],
                    )?;
                }
            }
            sheet.gap(ui)?;
            sheet.row(ui, Row::new(&choose), |ui| {
                let intent = ui.intent("android.intent.action.OPEN_DOCUMENT")?;
                let any = ui.js("*/*")?;
                ui.env.call_method(
                    &intent,
                    "setType",
                    "(Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&any).into()],
                )?;
                let types = ui.env.new_object_array(
                    FONT_TYPES.len() as i32,
                    "java/lang/String",
                    jni::objects::JObject::null(),
                )?;
                for (i, kind) in FONT_TYPES.iter().enumerate() {
                    let kind = ui.js(kind)?;
                    ui.env.set_object_array_element(&types, i as i32, kind)?;
                }
                let key = ui.js("android.intent.extra.MIME_TYPES")?;
                ui.env.call_method(
                    &intent,
                    "putExtra",
                    "(Ljava/lang/String;[Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&key).into(), (&types).into()],
                )?;
                ui.open_document(&intent, FONT_REQUEST)
            })?;
            Ok(())
        })
    }

    /// The copy cannot be interrupted, so the choice is stored with it:
    /// leaving Settings mid-copy must not swap the file and leave the setting behind.
    fn install_font(&mut self, uri: GlobalRef) -> Result {
        self.persistent(|ui| {
            ui.background_work(
                move |env, context| {
                    let installed = font::install(env, context, uri.as_obj());
                    if installed {
                        let prefs = crate::prefs::open(env, context, crate::prefs::NAME)?;
                        let editor = env
                            .call_method(
                                &prefs,
                                "edit",
                                "()Landroid/content/SharedPreferences$Editor;",
                                &[],
                            )?
                            .l()?;
                        let key = env.new_string("FONT_CHOICE")?;
                        env.call_method(
                            &editor,
                            "putInt",
                            "(Ljava/lang/String;I)Landroid/content/SharedPreferences$Editor;",
                            &[(&key).into(), font::CUSTOM.into()],
                        )?;
                        env.call_method(&editor, "apply", "()V", &[])?;
                        crate::prefs::count_write();
                    }
                    Ok(installed)
                },
                |ui, installed| {
                    if installed {
                        // The worker wrote the file; this keeps the activity's copy in step.
                        ui.set_int("FONT_CHOICE", font::CUSTOM)?;
                        ui.state.documents.font = None;
                    }
                    if ui.state.page != Page::Settings {
                        return Ok(());
                    }
                    // Also when Custom was already chosen: the file behind it changed.
                    if installed {
                        return ui.refresh();
                    }
                    let text = ui.s("font_file_unusable");
                    ui.toast(&text)
                },
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_streams_require_eof_at_the_exact_size_limit() {
        for (capacity, limit) in [(8192, settings::MAX_BYTES), (64 * 1024, 32 * 1024 * 1024)] {
            assert_eq!(
                chunk_len(capacity, capacity, limit),
                Some(capacity as usize)
            );
            assert_eq!(chunk_len(17, capacity, 17), Some(17));
            assert_eq!(chunk_len(18, capacity, 17), None);
            assert_eq!(chunk_len(1, capacity, 0), None);
            assert_eq!(chunk_len(-1, capacity, 0), Some(0));
            for invalid in [-2, 0, capacity + 1] {
                assert_eq!(chunk_len(invalid, capacity, limit), None);
            }
        }
    }
}
