//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
pub(crate) fn service_result(
    _ui: &mut Ui,
    _request: i32,
    _result: i32,
    _data: &Obj,
) -> Result<bool> {
    Ok(Default::default())
}
pub(crate) fn sync_import(_ui: &mut Ui) -> Result {
    Ok(())
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn lock(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn notifications(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn quiet(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn resume_services(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn install_lock_target(&mut self, _v: &Obj) -> Result {
        Ok(())
    }
    pub(crate) fn quiet_settings(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn lock_settings(&mut self) -> Result {
        Ok(())
    }
}
