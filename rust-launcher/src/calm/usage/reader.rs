//! Resolve the five methods once per query. A scan can cross thousands of
//! rows, including records that only need getNextEvent and getEventType.
use super::{Event, text, tracks_session};
use crate::{Obj, Result};
use jni::{
    JNIEnv,
    errors::{Error, JniError},
    objects::{JMethodID, JValue},
    signature::{
        Primitive::{Boolean, Int, Long},
        ReturnType::{Object, Primitive},
    },
};

/// The receivers keep their classes and method IDs valid until the scan's
/// local frame ends. Only `query` can construct this pair or choose its IDs.
pub(super) struct Reader<'j> {
    cursor: Obj<'j>,
    row: Obj<'j>,
    advance: JMethodID,
    kind: JMethodID,
    package: JMethodID,
    class: JMethodID,
    timestamp: JMethodID,
}

impl<'j> Reader<'j> {
    pub(super) fn query(
        env: &mut JNIEnv<'j>,
        manager: &Obj,
        start: i64,
        end: i64,
    ) -> Result<Option<Self>> {
        let cursor = env
            .call_method(
                manager,
                "queryEvents",
                "(JJ)Landroid/app/usage/UsageEvents;",
                &[start.into(), end.into()],
            )?
            .l()?;
        if cursor.is_null() {
            return Ok(None);
        }
        let cursor_class = env.find_class("android/app/usage/UsageEvents")?;
        if !env.is_instance_of(&cursor, &cursor_class)? {
            return Err(Error::JniCall(JniError::InvalidArguments));
        }
        let row = env.new_object("android/app/usage/UsageEvents$Event", "()V", &[])?;
        let row_class = env.get_object_class(&row)?;
        Ok(Some(Self {
            cursor,
            row,
            advance: env.get_method_id(
                &cursor_class,
                "getNextEvent",
                "(Landroid/app/usage/UsageEvents$Event;)Z",
            )?,
            kind: env.get_method_id(&row_class, "getEventType", "()I")?,
            package: env.get_method_id(&row_class, "getPackageName", "()Ljava/lang/String;")?,
            class: env.get_method_id(&row_class, "getClassName", "()Ljava/lang/String;")?,
            timestamp: env.get_method_id(&row_class, "getTimeStamp", "()J")?,
        }))
    }

    pub(super) fn next(&mut self, env: &mut JNIEnv<'j>) -> Result<Option<Event>> {
        loop {
            // SAFETY: query checked the cursor against the class declaring
            // getNextEvent(Event)Z and created its one Event argument.
            let more = unsafe {
                env.call_method_unchecked(
                    &self.cursor,
                    self.advance,
                    Primitive(Boolean),
                    &[JValue::Object(&self.row).as_jni()],
                )?
            };
            if !more.z()? {
                return Ok(None);
            }
            // SAFETY: kind was resolved as ()I on this exact row's class.
            let kind =
                unsafe { env.call_method_unchecked(&self.row, self.kind, Primitive(Int), &[])? }
                    .i()?;
            if !tracks_session(kind) {
                continue;
            }
            // Keep only owned data across iterations, including on errors.
            return env.with_local_frame(8, |env| {
                // SAFETY: both IDs come from this row's class, take no
                // arguments and return String references, possibly null.
                let (package, class) = unsafe {
                    (
                        env.call_method_unchecked(&self.row, self.package, Object, &[])?
                            .l()?,
                        env.call_method_unchecked(&self.row, self.class, Object, &[])?
                            .l()?,
                    )
                };
                let package = text(env, &package)?;
                let class = text(env, &class)?;
                // SAFETY: timestamp was resolved as ()J on this row's class.
                let time = unsafe {
                    env.call_method_unchecked(&self.row, self.timestamp, Primitive(Long), &[])?
                }
                .j()?;
                Ok(Some(Event {
                    kind,
                    package,
                    class,
                    time,
                }))
            });
        }
    }
}
