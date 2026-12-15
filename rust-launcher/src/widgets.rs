//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {}
pub(crate) fn start(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn stop(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn destroy(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn pick(_ui: &mut Ui) -> Result {
    Ok(())
}
pub(crate) fn activity_result(
    _ui: &mut Ui,
    _request: i32,
    _result: i32,
    _data: &Obj,
) -> Result<bool> {
    Ok(Default::default())
}
