//! Opt-in private diagnostics. Panic payloads, Java exception messages, user
//! input and preference values never enter the report or the system log.
use crate::{Obj, Result, Ui, bridge, prefs, sheet::Row};
use jni::JNIEnv;
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

static TARGET: OnceLock<PathBuf> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);
const MAX: usize = 64 * 1024;

pub(super) fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        clear();
    }
}
fn clear() {
    if let Some(file) = TARGET.get() {
        let _ = std::fs::remove_file(file);
    }
}

pub(super) fn install(env: &mut JNIEnv, ctx: &Obj) -> Result {
    // Let Android start loading preferences while we resolve the report path.
    let store = prefs::open(env, ctx, prefs::NAME)?;
    let file = env
        .call_method(ctx, "getNoBackupFilesDir", "()Ljava/io/File;", &[])?
        .l()?;
    if file.is_null() {
        return Ok(());
    }
    let path = PathBuf::from(bridge::to_string(env, &file)?).join("crash.txt");
    let key = env.new_string("CRASH_REPORTS_ENABLED")?;
    let enabled = env
        .call_method(
            &store,
            "getBoolean",
            "(Ljava/lang/String;Z)Z",
            &[(&key).into(), false.into()],
        )?
        .z()?;
    if TARGET.set(path).is_ok() {
        set_enabled(enabled);
        std::panic::set_hook(Box::new(|info| {
            if !ENABLED.load(Ordering::Relaxed) {
                return;
            }
            let Some(file) = TARGET.get() else { return };
            let location = info.location().map_or_else(
                || "unknown".into(),
                |l| {
                    format!(
                        "{}:{}",
                        l.file().rsplit('/').next().unwrap_or_default(),
                        l.line()
                    )
                },
            );
            let report = format!(
                "Parem Rust {}\n{}\n{}\n{}",
                option_env!("PAREM_VERSION_NAME").unwrap_or(env!("CARGO_PKG_VERSION")),
                crate::now_ms(),
                location,
                std::backtrace::Backtrace::force_capture()
            );
            let mut end = MAX.min(report.len());
            while !report.is_char_boundary(end) {
                end -= 1;
            }
            let _ = std::fs::write(file, &report[..end]);
        }));
    }
    Ok(())
}

pub(super) fn show_pending(ui: &mut Ui) -> Result {
    if !ui.boolean("CRASH_REPORTS_ENABLED", false) {
        return Ok(());
    }
    let Some(file) = TARGET.get() else {
        return Ok(());
    };
    let Ok(report) = std::fs::read_to_string(file) else {
        return Ok(());
    };
    if report.is_empty() || report.len() > MAX {
        clear();
        return Ok(());
    }
    let report = Rc::new(report);
    ui.sheet(|ui, sheet| {
        let title = ui.s("crash_report_title");
        let body = ui.s("crash_report_body");
        sheet.title(ui, &title)?;
        sheet.message(ui, &body)?;
        let send = ui.s("crash_report_send");
        let outgoing = report.clone();
        sheet.row(ui, Row::new(&send), move |ui| {
            let intent = ui.intent("android.intent.action.SEND")?;
            let ty = ui.js("text/plain")?;
            ui.env.call_method(
                &intent,
                "setType",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[(&ty).into()],
            )?;
            let subject = ui.s("crash_report_subject");
            for (extra, text) in [
                ("android.intent.extra.SUBJECT", &subject),
                ("android.intent.extra.TEXT", outgoing.as_ref()),
            ] {
                let key = ui.js(extra)?;
                let text = ui.js(text)?;
                ui.env.call_method(
                    &intent,
                    "putExtra",
                    "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                    &[(&key).into(), (&text).into()],
                )?;
            }
            let chooser = ui
                .env
                .call_static_method(
                    "android/content/Intent",
                    "createChooser",
                    "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                    &[(&intent).into(), (&Obj::null()).into()],
                )?
                .l()?;
            ui.start_intent(&chooser)
        })?;
        let copy = ui.s("crash_report_copy");
        let clipboard = report.clone();
        sheet.row(ui, Row::new(&copy), move |ui| {
            let mgr = ui.service("clipboard")?;
            let text = ui.js(&clipboard)?;
            let data = ui
                .env
                .call_static_method(
                    "android/content/ClipData",
                    "newPlainText",
                    "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                    &[(&Obj::null()).into(), (&text).into()],
                )?
                .l()?;
            ui.env.call_method(
                &mgr,
                "setPrimaryClip",
                "(Landroid/content/ClipData;)V",
                &[(&data).into()],
            )?;
            let copied = ui.s("copied");
            ui.toast(&copied)
        })?;
        let discard = ui.s("crash_report_discard");
        sheet.row(ui, Row::new(&discard).dimmed(), |_| Ok(()))?;
        sheet.gap(ui)?;
        sheet.message(ui, &report)?;
        sheet.on_dismiss(|_| {
            clear();
            Ok(())
        });
        Ok(())
    })
}
