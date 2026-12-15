//! API scaffold for the parallel Android port.
#![allow(unused_imports)]
use crate::{App, Obj, Result, Ui};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Int(i32),
    Long(i64),
    Boolean(bool),
    Float(f32),
    String(String),
    Strings(BTreeSet<String>),
}
#[derive(Default)]
pub(crate) struct Store {
    pub values: BTreeMap<String, Value>,
}
pub(crate) fn open<'j>(_env: &mut jni::JNIEnv<'j>, _ctx: &Obj, _filename: &str) -> Result<Obj<'j>> {
    Ok(Obj::null())
}
pub(crate) fn device_key(_key: &str) -> bool {
    Default::default()
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn read_prefs(&mut self) -> Result {
        Ok(())
    }
    pub(crate) fn replace_prefs(&mut self, _values: BTreeMap<String, Value>) -> Result {
        Ok(())
    }
    pub(crate) fn string(&self, _key: &str) -> String {
        Default::default()
    }
    pub(crate) fn int(&self, _key: &str, _fallback: i32) -> i32 {
        Default::default()
    }
    pub(crate) fn long(&self, _key: &str, _fallback: i64) -> i64 {
        Default::default()
    }
    pub(crate) fn boolean(&self, _key: &str, _fallback: bool) -> bool {
        Default::default()
    }
    pub(crate) fn float(&self, _key: &str, _fallback: f32) -> f32 {
        Default::default()
    }
    pub(crate) fn strings(&self, _key: &str) -> BTreeSet<String> {
        Default::default()
    }
    pub(crate) fn has(&self, _key: &str) -> bool {
        Default::default()
    }
    pub(crate) fn set_string(&mut self, _key: &str, _value: &str) -> Result {
        Ok(())
    }
    pub(crate) fn set_int(&mut self, _key: &str, _value: i32) -> Result {
        Ok(())
    }
    pub(crate) fn set_long(&mut self, _key: &str, _value: i64) -> Result {
        Ok(())
    }
    pub(crate) fn set_boolean(&mut self, _key: &str, _value: bool) -> Result {
        Ok(())
    }
    pub(crate) fn set_float(&mut self, _key: &str, _value: f32) -> Result {
        Ok(())
    }
    pub(crate) fn set_strings(&mut self, _key: &str, _value: &BTreeSet<String>) -> Result {
        Ok(())
    }
    pub(crate) fn remove(&mut self, _key: &str) -> Result {
        Ok(())
    }
}
