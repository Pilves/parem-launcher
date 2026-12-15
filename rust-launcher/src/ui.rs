//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
pub(crate) fn insets(_env: &mut jni::JNIEnv, _view: &Obj, _insets: &Obj) -> Result {
    Ok(())
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn configure_window(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn update_style(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn s(&mut self, _key: &str) -> String {
        Default::default()
    }
    pub(crate) fn dp(&self, _v: i32) -> i32 {
        Default::default()
    }
    pub(crate) fn js(&self, _s: &str) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn str(&mut self, _value: &Obj) -> Result<String> {
        Ok(Default::default())
    }
    pub(crate) fn column(&mut self) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn row(&mut self) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn text(&mut self, _s: &str, _sp: f32) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn view(&mut self, _name: &str) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn edit(&mut self, _hint: &str, _value: &str) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn scroll(&mut self, _v: &Obj) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn find(&mut self, _id: i32) -> Result<Obj<'j>> {
        Ok(Obj::null())
    }
    pub(crate) fn add(&mut self, _parent: &Obj, _child: &Obj, _width: i32, _height: i32) -> Result {
        Ok(())
    }
    pub(crate) fn weight(
        &mut self,
        _parent: &Obj,
        _child: &Obj,
        _width: i32,
        _height: i32,
        _weight: f32,
    ) -> Result {
        Ok(())
    }
    pub(crate) fn pad(&mut self, _v: &Obj, _l: i32, _t: i32, _r: i32, _b: i32) -> Result {
        Ok(())
    }
    pub(crate) fn color(&mut self, _v: &Obj, _argb: i32) -> Result {
        Ok(())
    }
    pub(crate) fn background(&mut self, _v: &Obj, _argb: i32) -> Result {
        Ok(())
    }
    pub(crate) fn gravity(&mut self, _v: &Obj, _g: i32) -> Result {
        Ok(())
    }
    pub(crate) fn set_text(&mut self, _v: &Obj, _s: &str) -> Result {
        Ok(())
    }
    pub(crate) fn set_id(&mut self, _v: &Obj, _id: i32) -> Result {
        Ok(())
    }
    pub(crate) fn describe(&mut self, _v: &Obj, _s: &str) -> Result {
        Ok(())
    }
    pub(crate) fn show(&mut self, _v: &Obj) -> Result {
        Ok(())
    }
    pub(crate) fn focus(&mut self, _v: &Obj, _keyboard: bool) -> Result {
        Ok(())
    }
    pub(crate) fn hide_keyboard(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn dialog(&mut self, _title: &str, _v: &Obj) -> Result {
        Ok(())
    }
    pub(crate) fn dismiss(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn after_dismiss(&mut self, _f: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        Ok(())
    }
    pub(crate) fn clear(&mut self, _v: &Obj) -> Result {
        Ok(())
    }
    pub(crate) fn toast(&mut self, _s: &str) -> Result {
        Ok(())
    }
}
