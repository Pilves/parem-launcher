//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {}
pub(crate) fn render(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn reset(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn back(_ui: &mut Ui) -> Result<bool> {
    Ok(Default::default())
}
pub(crate) fn apps_ready(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn permission_result(_ui: &mut Ui, _request: i32, _granted: bool) -> Result<bool> {
    Ok(Default::default())
}
pub(crate) fn seed(_ui: &mut Ui, _s: &str) -> Result {
    Ok(())
}
pub(crate) fn clear_history(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn record_launch(_ui: &mut Ui, _app: &App) -> Result {
    Ok(())
}
pub(crate) fn contact_search(_ui: &mut Ui, _enabled: bool) -> Result {
    Ok(())
}
pub(crate) fn activity_result(_ui: &mut Ui, _request: i32, _result: i32) -> Result<bool> {
    Ok(false)
}
