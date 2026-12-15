//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{Obj, Result, Ui};
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct App {
    pub label: String,
    pub package: String,
    pub activity: String,
    pub user: i32,
    pub private: bool,
    pub installed: i64,
}
impl App {
    pub fn user_string(&self) -> String {
        format!("UserHandle{{{}}}", self.user)
    }
    pub fn key(&self) -> String {
        format!("{}|{}", self.package, self.user_string())
    }
}
pub(crate) fn dialer(_ui: &mut Ui) -> Result<String> {
    Ok(Default::default())
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn icon(&mut self, _v: &Obj, _app: &App) -> Result {
        Ok(())
    }
    pub(crate) fn label(&self, _app: &App) -> String {
        Default::default()
    }
    pub(crate) fn app(&self, _key: &str) -> Option<App> {
        Default::default()
    }
    pub(crate) fn launch(&mut self, _app: &App) -> Result {
        Ok(())
    }
    pub(crate) fn launch_direct(&mut self, _app: &App) -> Result {
        Ok(())
    }
    pub(crate) fn launch_shortcut(&mut self, _app: &App, _id: &str) -> Result {
        Ok(())
    }
    pub(crate) fn open_url(&mut self, _url: &str) -> Result {
        Ok(())
    }
    pub(crate) fn start_action(&mut self, _action: &str, _data: Option<&str>) -> Result {
        Ok(())
    }
    pub(crate) fn start_intent(&mut self, _i: &Obj) -> Result {
        Ok(())
    }
    pub(crate) fn start_for_result(&mut self, _i: &Obj, _code: i32) -> Result {
        Ok(())
    }
    pub(crate) fn intent(&mut self, _action: &str) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn service(&mut self, _name: &str) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn user_handle(&mut self, _user: i32) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn set_default_home(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn is_default_home(&mut self) -> bool {
        Default::default()
    }
    pub(crate) fn web_search(&mut self, _query: &str) -> Result {
        Ok(())
    }
    pub(crate) fn reload_apps(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn hide_private_apps(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn unmonitor_apps(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn invalidate_apps(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn can_be_home(&mut self) -> bool {
        false
    }
    pub(crate) fn start_gated(&mut self, _i: &Obj) -> Result {
        Ok(())
    }
    pub(crate) fn monitor_apps(&mut self) -> Result {
        Ok(())
    }
}
