//! Today's screen time per app, from the system's usage event log.
use crate::{App, Result, Ui};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct State {}

/// "No access", "could not read" and "no usage" are different answers for a launch gate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reading {
    /// Foreground milliseconds today by package. Empty means nothing was used.
    Available(BTreeMap<String, i64>),
    NoAccess,
    Failed,
}

impl<'j> Ui<'_, 'j> {
    /// Reads today's usage off the main thread, at most once a minute, then calls `done`.
    pub(crate) fn read_usage(
        &mut self,
        _done: impl Fn(&mut Ui, Reading) -> Result + 'static,
    ) -> Result {
        Ok(())
    }
    pub(crate) fn usage_granted(&mut self) -> bool {
        false
    }
    pub(crate) fn usage_minutes(&mut self, _app: &App) -> i32 {
        0
    }
}
