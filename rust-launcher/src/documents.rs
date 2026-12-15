//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {}
pub(crate) fn font(_ui: &mut Ui) -> Result<Option<jni::objects::GlobalRef>> {
    Ok(Default::default())
}
pub(crate) fn activity_result(
    _ui: &mut Ui,
    _request: i32,
    _result: i32,
    _data: &Obj,
) -> Result<bool> {
    Ok(Default::default())
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn export_settings(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn import_settings(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn pick_font(&mut self) -> Result {
        Ok(())
    }
}
