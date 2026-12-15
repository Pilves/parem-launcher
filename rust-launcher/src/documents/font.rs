//! The user's own font file, ported from CustomFont. A theme cannot name a
//! file picked at runtime, so the typeface is handed to the views instead.
use super::{clear, copy_chunks, with_stream};
use crate::{Obj, Result};
use jni::{JNIEnv, objects::GlobalRef};

const FILE: &str = "custom_font";
const TEMP: &str = "custom_font.tmp";
const MAX_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const CUSTOM: i32 = 5;

/// Where `install` keeps the font. Not exported or backed up, so it may be missing.
pub(crate) fn file<'j>(env: &mut JNIEnv<'j>, context: &Obj, name: &str) -> Result<Obj<'j>> {
    let dir = env
        .call_method(context, "getFilesDir", "()Ljava/io/File;", &[])?
        .l()?;
    let name = env.new_string(name)?;
    env.new_object(
        "java/io/File",
        "(Ljava/io/File;Ljava/lang/String;)V",
        &[(&dir).into(), (&name).into()],
    )
}

/// The file's modification time, 0 when there is none.
pub(crate) fn stamp(env: &mut JNIEnv, context: &Obj) -> Result<i64> {
    env.with_local_frame(4, |env| {
        let file = file(env, context, FILE)?;
        env.call_method(&file, "lastModified", "()J", &[])?.j()
    })
}

/// The typeface, or None for anything Android cannot load as a font.
/// Glyphs the font lacks come from the system font.
fn load(env: &mut JNIEnv, file: &Obj) -> Option<GlobalRef> {
    let face = env.with_local_frame(8, |env| -> Result<GlobalRef> {
        let font = env.new_object(
            "android/graphics/fonts/Font$Builder",
            "(Ljava/io/File;)V",
            &[file.into()],
        )?;
        let font = env
            .call_method(&font, "build", "()Landroid/graphics/fonts/Font;", &[])?
            .l()?;
        let family = env.new_object(
            "android/graphics/fonts/FontFamily$Builder",
            "(Landroid/graphics/fonts/Font;)V",
            &[(&font).into()],
        )?;
        let family = env
            .call_method(
                &family,
                "build",
                "()Landroid/graphics/fonts/FontFamily;",
                &[],
            )?
            .l()?;
        let builder = env.new_object(
            "android/graphics/Typeface$CustomFallbackBuilder",
            "(Landroid/graphics/fonts/FontFamily;)V",
            &[(&family).into()],
        )?;
        let sans = env.new_string("sans-serif")?;
        env.call_method(
            &builder,
            "setSystemFallback",
            "(Ljava/lang/String;)Landroid/graphics/Typeface$CustomFallbackBuilder;",
            &[(&sans).into()],
        )?;
        let face = env
            .call_method(&builder, "build", "()Landroid/graphics/Typeface;", &[])?
            .l()?;
        env.new_global_ref(face)
    });
    clear(env);
    face.ok()
}

pub(crate) fn load_current(env: &mut JNIEnv, context: &Obj) -> Result<Option<GlobalRef>> {
    env.with_local_frame(4, |env| {
        let file = file(env, context, FILE)?;
        Ok(load(env, &file))
    })
}

/// Copies the picked document in as the font file. False, with the previous
/// file untouched, when it is too large or not a font Android can load.
pub(crate) fn install(env: &mut JNIEnv, context: &Obj, uri: &Obj) -> bool {
    // The provider may still be copying a previous choice. Share the
    // temporary file only after its writer has finished or rolled back.
    static COPYING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = COPYING.lock().unwrap_or_else(|e| e.into_inner());
    let installed = env.with_local_frame(16, |env| -> Result<bool> {
        let incoming = file(env, context, TEMP)?;
        let copied = copy(env, context, uri, &incoming);
        clear(env);
        let done = match copied {
            Ok(true) => {
                load(env, &incoming).is_some() && {
                    let target = file(env, context, FILE)?;
                    env.call_method(
                        &incoming,
                        "renameTo",
                        "(Ljava/io/File;)Z",
                        &[(&target).into()],
                    )?
                    .z()?
                }
            }
            _ => false,
        };
        clear(env);
        env.call_method(&incoming, "delete", "()Z", &[])?;
        Ok(done)
    });
    clear(env);
    installed.unwrap_or(false)
}

fn copy(env: &mut JNIEnv, context: &Obj, uri: &Obj, target: &Obj) -> Result<bool> {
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
        return Ok(false);
    }
    with_stream(env, &input, |env| {
        let output = env.new_object(
            "java/io/FileOutputStream",
            "(Ljava/io/File;)V",
            &[target.into()],
        )?;
        with_stream(env, &output, |env| {
            copy_chunks(env, &input, 64 * 1024, MAX_BYTES, |env, chunk, n| {
                env.call_method(
                    &output,
                    "write",
                    "([BII)V",
                    &[chunk.into(), 0.into(), (n as i32).into()],
                )?
                .v()
            })
        })
    })
}
