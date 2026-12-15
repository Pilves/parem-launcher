//! An ADW pack is indexed away from the UI thread. Keep constant states,
//! never Drawable instances with another view's bounds or callback.
use crate::{App, Obj, Page, Result, Ui, bridge, drawer};
use jni::{JNIEnv, objects::GlobalRef};
use std::collections::{HashMap, VecDeque};

const LIMIT: usize = 96;
#[derive(Default)]
pub(crate) struct Icons {
    stamp: Option<i64>,
    requested: String,
    pack: Option<Pack>,
    cache: VecDeque<(String, GlobalRef)>,
}
impl Icons {
    pub(crate) fn is_current(&self) -> bool {
        self.stamp == Some(super::package_stamp())
    }

    fn accepts(&self, requested: &str, stamp: i64) -> bool {
        self.stamp == Some(stamp) && self.requested == requested && self.is_current()
    }
}
struct Pack {
    resources: GlobalRef,
    names: HashMap<String, String>,
}

fn index_item(names: &mut HashMap<String, String>, component: &str, drawable: String) {
    if component.is_empty() || drawable.is_empty() {
        return;
    }
    let path = component
        .strip_prefix("ComponentInfo{")
        .unwrap_or(component)
        .trim_end_matches('}');
    if let Some((package, _)) = path.split_once('/') {
        names
            .entry(package.to_owned())
            .or_insert_with(|| drawable.clone());
        names.insert(path.to_owned(), drawable);
    }
}
fn parse(env: &mut JNIEnv, parser: &Obj) -> Result<HashMap<String, String>> {
    let mut names = HashMap::new();
    let component = env.new_string("component")?;
    let drawable = env.new_string("drawable")?;
    loop {
        let event = env.call_method(parser, "next", "()I", &[])?.i()?;
        if event == 1 {
            break;
        }
        if event != 2 {
            continue;
        }
        env.with_local_frame(16, |env| -> Result {
            let tag = env
                .call_method(parser, "getName", "()Ljava/lang/String;", &[])?
                .l()?;
            if bridge::to_string(env, &tag)? != "item" {
                return Ok(());
            }
            let mut field = |key: &Obj| -> Result<String> {
                let attr = env
                    .call_method(
                        parser,
                        "getAttributeValue",
                        "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                        &[(&Obj::null()).into(), key.into()],
                    )?
                    .l()?;
                bridge::to_string(env, &attr)
            };
            index_item(&mut names, &field(&component)?, field(&drawable)?);
            Ok(())
        })?;
    }
    Ok(names)
}
fn pack(env: &mut JNIEnv, ctx: &Obj, name: &str) -> Result<Pack> {
    let manager = env
        .call_method(
            ctx,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let package = env.new_string(name)?;
    let res = env
        .call_method(
            &manager,
            "getResourcesForApplication",
            "(Ljava/lang/String;)Landroid/content/res/Resources;",
            &[(&package).into()],
        )?
        .l()?;
    let key = env.new_string("appfilter")?;
    let ty = env.new_string("xml")?;
    let id = env
        .call_method(
            &res,
            "getIdentifier",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[(&key).into(), (&ty).into(), (&package).into()],
        )?
        .i()?;
    let (parser, file) = if id == 0 {
        let assets = env
            .call_method(
                &res,
                "getAssets",
                "()Landroid/content/res/AssetManager;",
                &[],
            )?
            .l()?;
        let path = env.new_string("appfilter.xml")?;
        let stream = env
            .call_method(
                &assets,
                "open",
                "(Ljava/lang/String;)Ljava/io/InputStream;",
                &[(&path).into()],
            )?
            .l()?;
        let parser = env
            .call_static_method(
                "android/util/Xml",
                "newPullParser",
                "()Lorg/xmlpull/v1/XmlPullParser;",
                &[],
            )?
            .l()?;
        let charset = env.new_string("UTF-8")?;
        env.call_method(
            &parser,
            "setInput",
            "(Ljava/io/InputStream;Ljava/lang/String;)V",
            &[(&stream).into(), (&charset).into()],
        )?;
        (parser, stream)
    } else {
        let parser = env
            .call_method(
                &res,
                "getXml",
                "(I)Landroid/content/res/XmlResourceParser;",
                &[id.into()],
            )?
            .l()?;
        let file = env.new_local_ref(&parser)?;
        (parser, file)
    };
    let names = parse(env, &parser);
    if names.is_err() {
        env.exception_clear()?;
    }
    env.call_method(file, "close", "()V", &[])?;
    Ok(Pack {
        resources: env.new_global_ref(res)?,
        names: names?,
    })
}
impl<'j> Ui<'_, 'j> {
    pub(crate) fn prepare_icons(&mut self) -> Result {
        let name = if self.boolean("SHOW_ICONS", false) {
            self.string("ICON_PACK_PACKAGE")
        } else {
            String::new()
        };
        let stamp = super::package_stamp();
        if self.state.icons.accepts(&name, stamp) {
            return Ok(());
        }
        self.state.icons = Icons {
            stamp: Some(stamp),
            requested: name.clone(),
            ..Default::default()
        };
        if name.is_empty() {
            return Ok(());
        }
        let requested = name.clone();
        self.persistent(|ui| {
            ui.background_work(
                move |env, ctx| match pack(env, ctx, &name) {
                    Ok(pack) => Ok(Some(pack)),
                    Err(_) => {
                        env.exception_clear()?;
                        Ok(None)
                    }
                },
                move |ui, pack| {
                    if pack.is_some() && ui.state.icons.accepts(&requested, stamp) {
                        ui.state.icons.pack = pack;
                        ui.state.icons.cache.clear();
                        match ui.state.page {
                            Page::Drawer | Page::Hidden | Page::Picker => drawer::icons_ready(ui)?,
                            Page::Home if ui.state.dialogs.is_empty() => ui.refresh()?,
                            Page::Home => ui.state.refresh_pending = true,
                            _ => {}
                        }
                    }
                    Ok(())
                },
            )
        })
    }
    fn packed_icon(&mut self, app: &App) -> Result<Option<Obj<'j>>> {
        if app.user != self.state.user {
            return Ok(None);
        }
        let Some(pack) = &self.state.icons.pack else {
            return Ok(None);
        };
        let key = format!("{}/{}", app.package, app.activity);
        let Some(name) = pack
            .names
            .get(&key)
            .or_else(|| pack.names.get(&app.package))
        else {
            return Ok(None);
        };
        let value = self.js(name)?;
        let ty = self.js("drawable")?;
        let package = self.js(&self.state.icons.requested)?;
        let id = self
            .env
            .call_method(
                &pack.resources,
                "getIdentifier",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
                &[(&value).into(), (&ty).into(), (&package).into()],
            )?
            .i()?;
        if id == 0 {
            return Ok(None);
        }
        Ok(Some(
            self.env
                .call_method(
                    &pack.resources,
                    "getDrawable",
                    "(ILandroid/content/res/Resources$Theme;)Landroid/graphics/drawable/Drawable;",
                    &[id.into(), (&Obj::null()).into()],
                )?
                .l()?,
        ))
    }
    fn system_icon(&mut self, app: &App) -> Result<Obj<'j>> {
        let component = self.component(app)?;
        if app.user == self.state.user {
            let pm = self.pm()?;
            return self
                .env
                .call_method(
                    &pm,
                    "getActivityIcon",
                    "(Landroid/content/ComponentName;)Landroid/graphics/drawable/Drawable;",
                    &[(&component).into()],
                )?
                .l();
        }
        let launcher = self.service("launcherapps")?;
        let intent = self.intent("android.intent.action.MAIN")?;
        self.env.call_method(
            &intent,
            "setComponent",
            "(Landroid/content/ComponentName;)Landroid/content/Intent;",
            &[(&component).into()],
        )?;
        let profile = self.user_handle(app.user)?;
        let info=self.env.call_method(&launcher,"resolveActivity","(Landroid/content/Intent;Landroid/os/UserHandle;)Landroid/content/pm/LauncherActivityInfo;",&[(&intent).into(),(&profile).into()])?.l()?;
        if info.is_null() {
            return Ok(Obj::null());
        }
        self.env
            .call_method(
                &info,
                "getBadgedIcon",
                "(I)Landroid/graphics/drawable/Drawable;",
                &[0.into()],
            )?
            .l()
    }
    fn drawable(&mut self, app: &App) -> Result<Obj<'j>> {
        let key = format!("{}|{}", app.key(), app.activity);
        let cache = &mut self.state.icons.cache;
        if let Some(index) = cache.iter().position(|(id, _)| id == &key)
            && let Some(pair) = cache.remove(index)
        {
            let v = self
                .env
                .call_method(
                    &pair.1,
                    "newDrawable",
                    "()Landroid/graphics/drawable/Drawable;",
                    &[],
                )?
                .l()?;
            cache.push_back(pair);
            return Ok(v);
        }
        let v = match self.packed_icon(app) {
            Ok(Some(v)) => v,
            Err(_) => {
                self.env.exception_clear()?;
                self.system_icon(app)?
            }
            Ok(None) => self.system_icon(app)?,
        };
        if !v.is_null() {
            let state = self
                .env
                .call_method(
                    &v,
                    "getConstantState",
                    "()Landroid/graphics/drawable/Drawable$ConstantState;",
                    &[],
                )?
                .l()?;
            if !state.is_null() {
                let cache = &mut self.state.icons.cache;
                cache.push_back((key, self.env.new_global_ref(state)?));
                if cache.len() > LIMIT {
                    cache.pop_front();
                }
            }
        }
        Ok(v)
    }
    /// One compound TextView keeps the Home label and icon in the same focus
    /// target and lets Android wrap long labels around the drawable.
    pub(crate) fn text_icon(&mut self, text: &Obj, app: &App) -> Result {
        let icon = self.drawable(app)?;
        if icon.is_null() {
            return Ok(());
        }
        let edge = self.dp(20);
        self.env.call_method(
            &icon,
            "setBounds",
            "(IIII)V",
            &[0.into(), 0.into(), edge.into(), edge.into()],
        )?;
        let empty = Obj::null();
        self.env.call_method(text, "setCompoundDrawablesRelative", "(Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;)V", &[(&icon).into(), (&empty).into(), (&empty).into(), (&empty).into()])?;
        self.env
            .call_method(
                text,
                "setCompoundDrawablePadding",
                "(I)V",
                &[self.dp(8).into()],
            )?
            .v()
    }
    pub fn icon(&mut self, image: &Obj, app: &App) -> Result {
        let drawable = self.drawable(app).unwrap_or_else(|_| {
            let _ = self.env.exception_clear();
            Obj::null()
        });
        self.env
            .call_method(
                image,
                "setImageDrawable",
                "(Landroid/graphics/drawable/Drawable;)V",
                &[(&drawable).into()],
            )?
            .v()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icon_pack_completion_must_match_name_and_package_snapshot() {
        let stamp = super::super::package_stamp();
        let old = stamp.wrapping_sub(1);
        let icons = Icons {
            requested: "pack".into(),
            stamp: Some(stamp),
            ..Default::default()
        };
        assert!(icons.accepts("pack", stamp));
        assert!(!icons.accepts("replaced", stamp));
        assert!(!icons.accepts("pack", old));
        let obsolete = Icons {
            stamp: Some(old),
            ..icons
        };
        assert!(!obsolete.accepts("pack", old));
        assert!(!Icons::default().is_current());
    }

    #[test]
    fn pack_prefers_the_activity_then_the_first_package_icon() {
        let mut names = HashMap::new();
        index_item(&mut names, "ComponentInfo{org.app/Main}", "first".into());
        index_item(&mut names, "org.app/Other", "second".into());
        assert_eq!(names["org.app/Main"], "first");
        assert_eq!(names["org.app/Other"], "second");
        assert_eq!(names["org.app"], "first");
    }
}
