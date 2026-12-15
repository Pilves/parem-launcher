//! Typed reads and writes of the main preferences file from a bare Context,
//! for jobs and workers that run without the activity's cache.
use crate::{Result, prefs};
use jni::{JNIEnv, objects::GlobalRef};

pub(crate) struct Prefs(GlobalRef);

impl Prefs {
    pub(crate) fn open(env: &mut JNIEnv, context: &crate::Obj) -> Result<Self> {
        let shared = prefs::open(env, context, prefs::NAME)?;
        Ok(Self(env.new_global_ref(shared)?))
    }

    pub(crate) fn int(&self, env: &mut JNIEnv, key: &str, fallback: i32) -> Result<i32> {
        let key = env.new_string(key)?;
        env.call_method(
            self.0.as_obj(),
            "getInt",
            "(Ljava/lang/String;I)I",
            &[(&key).into(), fallback.into()],
        )?
        .i()
    }

    pub(crate) fn long(&self, env: &mut JNIEnv, key: &str, fallback: i64) -> Result<i64> {
        let key = env.new_string(key)?;
        env.call_method(
            self.0.as_obj(),
            "getLong",
            "(Ljava/lang/String;J)J",
            &[(&key).into(), fallback.into()],
        )?
        .j()
    }

    pub(crate) fn boolean(&self, env: &mut JNIEnv, key: &str, fallback: bool) -> Result<bool> {
        let key = env.new_string(key)?;
        env.call_method(
            self.0.as_obj(),
            "getBoolean",
            "(Ljava/lang/String;Z)Z",
            &[(&key).into(), fallback.into()],
        )?
        .z()
    }

    pub(crate) fn string(&self, env: &mut JNIEnv, key: &str, fallback: &str) -> Result<String> {
        env.with_local_frame(4, |env| {
            let key = env.new_string(key)?;
            let fallback = env.new_string(fallback)?;
            let value = env
                .call_method(
                    self.0.as_obj(),
                    "getString",
                    "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[(&key).into(), (&fallback).into()],
                )?
                .l()?;
            crate::bridge::to_string(env, &value)
        })
    }

    pub(crate) fn put_int(&self, env: &mut JNIEnv, key: &str, value: i32) -> Result {
        self.put(env, key, "putInt", "I", value.into())
    }

    pub(crate) fn put_string(&self, env: &mut JNIEnv, key: &str, value: &str) -> Result {
        let value = env.new_string(value)?;
        self.put(env, key, "putString", "Ljava/lang/String;", (&value).into())
    }

    fn put(
        &self,
        env: &mut JNIEnv,
        key: &str,
        method: &str,
        sig: &str,
        value: jni::objects::JValue,
    ) -> Result {
        let key = env.new_string(key)?;
        let editor = env
            .call_method(
                self.0.as_obj(),
                "edit",
                "()Landroid/content/SharedPreferences$Editor;",
                &[],
            )?
            .l()?;
        env.call_method(
            &editor,
            method,
            format!("(Ljava/lang/String;{sig})Landroid/content/SharedPreferences$Editor;"),
            &[(&key).into(), value],
        )?;
        env.call_method(&editor, "apply", "()V", &[])?;
        Ok(())
    }
}
