//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {}
pub(crate) fn pin(_ui: &mut Ui, _app: &App) -> Result {
    Ok(())
}
pub(crate) fn render(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn reset(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn back(_ui: &mut Ui) -> Result<bool> {
    Ok(Default::default())
}
pub(crate) fn update_clock(_ui: &mut Ui) -> Result {
    Ok(())
}
