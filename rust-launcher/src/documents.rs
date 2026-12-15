//! Settings export and import, and the custom font file: the document
//! picker flows from AppInfoSettingsCard and AppearanceSettingsCard.
mod font;
mod settings;

use crate::{Obj, Page, Result, Ui, services, sheet::Row};
use jni::objects::GlobalRef;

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
        let out = env.new_object("java/io/ByteArrayOutputStream", "()V", &[])?;
        let chunk = env.new_byte_array(8192)?;
        let mut total = 0_usize;
        let complete = loop {
            let n = env
                .call_method(&input, "read", "([B)I", &[(&chunk).into()])?
                .i()?;
            let Ok(n) = usize::try_from(n) else {
                break true;
            };
            total += n;
            if total > limit {
                break false;
            }
            env.call_method(
                &out,
                "write",
                "([BII)V",
                &[(&chunk).into(), 0.into(), (n as i32).into()],
            )?;
        };
        env.call_method(&input, "close", "()V", &[])?;
        if !complete {
            return Ok(None);
        }
        let bytes = env.call_method(&out, "toByteArray", "()[B", &[])?.l()?;
        Ok(Some(env.convert_byte_array(
            jni::objects::JByteArray::from(bytes),
        )?))
    })
}

fn clear(env: &mut jni::JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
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
        let output = env
            .call_method(
                &resolver,
                "openOutputStream",
                "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                &[(&uri).into()],
            )?
            .l()?;
        // A provider without a stream wrote nothing; Kotlin still reported success.
        if !output.is_null() {
            let bytes = env.byte_array_from_slice(text.as_bytes())?;
            let written = env.call_method(&output, "write", "([B)V", &[(&bytes).into()]);
            clear(env);
            env.call_method(&output, "close", "()V", &[])?;
            written?;
        }
        Ok(())
    })
}

impl<'j> Ui<'_, 'j> {
    pub(crate) fn export_settings(&mut self) -> Result {
        let Some(text) = settings::export(&self.state.prefs.values) else {
            let failed = self.s("settings_export_failed_plain");
            return self.toast(&failed);
        };
        self.background_work(
            move |env, context| {
                let saved = save(env, context, &text).is_ok();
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
        let confirm = self.s("confirm");
        let cancel = self.s("cancel");
        self.sheet(|ui, sheet| {
            sheet.message(ui, &message)?;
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
                ui.start_for_result(&intent, IMPORT_REQUEST)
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
                    Ok(bytes.ok().flatten().and_then(|b| settings::parse(&b)))
                },
                |ui, imported| {
                    let Some(imported) = imported else {
                        let text = ui.s("settings_import_failed_plain");
                        return ui.toast(&text);
                    };
                    // Mid-session the file must not loosen Focus: ending it early goes through the countdown.
                    let focus = ui.focus_active();
                    let values = settings::merge(&ui.state.prefs.values, imported.clone(), focus);
                    ui.replace_prefs(values)?;
                    services::sync_import(ui)?;
                    let text = ui.s("settings_imported");
                    ui.toast(&text)?;
                    // In place of Kotlin's recreate(): jobs from the new settings, then a fresh screen.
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
                sheet.row(ui, Row::new(&label).choice(current == value), move |ui| {
                    if choice(ui) == value {
                        return Ok(());
                    }
                    ui.set_int("FONT_CHOICE", value)?;
                    ui.refresh()
                })?;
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
                ui.start_for_result(&intent, FONT_REQUEST)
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
