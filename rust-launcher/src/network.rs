//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {}

/// Work that runs without the activity. The number is its JobScheduler id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Wallpaper = 1,
    Theme = 2,
    FocusEnd = 3,
}
/// Replaces any pending run of the same job.
pub(crate) fn schedule_once(
    _env: &mut jni::JNIEnv,
    _context: &Obj,
    _job: Job,
    _delay_ms: i64,
) -> Result {
    Ok(())
}
pub(crate) fn cancel(_env: &mut jni::JNIEnv, _context: &Obj, _job: Job) -> Result {
    Ok(())
}
pub(crate) fn get(_env: &mut jni::JNIEnv, _url: &str, _max_bytes: usize) -> Result<String> {
    Ok(Default::default())
}
pub(crate) fn theme(_ui: &mut Ui) -> Result<Option<bool>> {
    Ok(Default::default())
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn resume_network(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn wallpaper(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn weather(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn theme_schedule(&mut self) -> Result {
        Ok(())
    }
}
