//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {}
pub(crate) fn render(_ui: &mut Ui) -> Result {
    Ok(())
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn open_setting(&mut self, _key: &str) -> Result {
        Ok(())
    }
}
