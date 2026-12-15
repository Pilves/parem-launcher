//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {}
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
