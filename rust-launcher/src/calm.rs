//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
mod graph;
pub(crate) mod usage;

use crate::{App, Obj, Result, Ui};
#[derive(Default)]
pub(crate) struct State {
    pub(crate) usage: usage::State,
}

/// The focus-end job: turns grayscale off again when a focus session runs out while the
/// launcher is not in front. There may be no activity, so it works from a bare context.
pub(crate) fn focus_ended(_env: &mut jni::JNIEnv, _context: &Obj) -> Result {
    Ok(())
}

impl<'j> Ui<'_, 'j> {
    pub(crate) fn quick_focus(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn grayscale(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn focus_settings(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn grayscale_settings(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn limit_settings(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn resume_calm(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn limit(&mut self, _app: &App) -> Result {
        Ok(())
    }
    pub(crate) fn pause_app(&mut self, _app: &App) -> Result {
        Ok(())
    }
    pub(crate) fn record_open(&mut self, _package: &str) -> Result {
        Ok(())
    }
    pub(crate) fn gate_package(
        &mut self,
        _package: &str,
        _f: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result {
        Ok(())
    }
    pub(crate) fn gate_app(
        &mut self,
        _app: &App,
        _f: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result {
        Ok(())
    }
    pub(crate) fn focus_active(&mut self) -> bool {
        Default::default()
    }
}
