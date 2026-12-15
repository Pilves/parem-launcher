use super::{App, service};
use crate::{Obj, Result, bridge, home_rules};
use jni::{JNIEnv, objects::JByteArray};

#[derive(Default)]
pub(super) struct Snapshot {
    pub apps: Vec<App>,
    pub profiles: Vec<i32>,
    pub private: Vec<i32>,
    pub complete: bool,
}

fn profile_id(key: &str) -> Option<i32> {
    key.strip_prefix("UserHandle{")?
        .strip_suffix('}')?
        .parse::<i32>()
        .ok()
        .filter(|n| *n >= 0)
}
fn size(env: &mut JNIEnv, list: &Obj) -> Result<i32> {
    env.call_method(list, "size", "()I", &[])?.i()
}
fn get<'j>(env: &mut JNIEnv<'j>, list: &Obj, i: i32) -> Result<Obj<'j>> {
    env.call_method(list, "get", "(I)Ljava/lang/Object;", &[i.into()])?
        .l()
}

fn is_private(env: &mut JNIEnv, launcher: &Obj, profile: &Obj, sdk: i32) -> Result<Option<bool>> {
    if sdk < 35 {
        return Ok(Some(false));
    }
    let info = env
        .call_method(
            launcher,
            "getLauncherUserInfo",
            "(Landroid/os/UserHandle;)Landroid/content/pm/LauncherUserInfo;",
            &[profile.into()],
        )?
        .l()?;
    if info.is_null() {
        return Ok(None);
    }
    let kind = env
        .call_method(&info, "getUserType", "()Ljava/lang/String;", &[])?
        .l()?;
    if kind.is_null() {
        return Ok(None);
    }
    let private = env
        .get_static_field(
            "android/os/UserManager",
            "USER_TYPE_PROFILE_PRIVATE",
            "Ljava/lang/String;",
        )?
        .l()?;
    Ok(Some(
        env.call_method(
            &kind,
            "equals",
            "(Ljava/lang/Object;)Z",
            &[(&private).into()],
        )?
        .z()?,
    ))
}

/// A saved launcher activity can move between updates. Ask Android for
/// the current entry of this exact package and profile, never a substitute.
pub(super) fn latest_activity(
    env: &mut JNIEnv,
    ctx: &Obj,
    profile: &Obj,
    package: &str,
) -> Result<Option<String>> {
    let launcher = service(env, ctx, "launcherapps")?;
    let name = env.new_string(package)?;
    let choices = env
        .call_method(
            &launcher,
            "getActivityList",
            "(Ljava/lang/String;Landroid/os/UserHandle;)Ljava/util/List;",
            &[(&name).into(), profile.into()],
        )?
        .l()?;
    let count = size(env, &choices)?;
    if count == 0 {
        return Ok(None);
    }
    let entry = get(env, &choices, count - 1)?;
    let component = env
        .call_method(
            &entry,
            "getComponentName",
            "()Landroid/content/ComponentName;",
            &[],
        )?
        .l()?;
    let actual = env
        .call_method(&component, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    if bridge::to_string(env, &actual)? != package {
        return Ok(None);
    }
    let class = env
        .call_method(&component, "getClassName", "()Ljava/lang/String;", &[])?
        .l()?;
    Ok(Some(bridge::to_string(env, &class)?))
}

fn entry(
    env: &mut JNIEnv,
    info: &Obj,
    collator: &Obj,
    user: i32,
    private: bool,
) -> Result<(Vec<u8>, App)> {
    let component = env
        .call_method(
            info,
            "getComponentName",
            "()Landroid/content/ComponentName;",
            &[],
        )?
        .l()?;
    let package = env
        .call_method(&component, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    let class = env
        .call_method(&component, "getClassName", "()Ljava/lang/String;", &[])?
        .l()?;
    let installed = env
        .call_method(info, "getFirstInstallTime", "()J", &[])?
        .j()?;
    let name = env
        .call_method(info, "getLabel", "()Ljava/lang/CharSequence;", &[])?
        .l()?;
    let app = App {
        package: bridge::to_string(env, &package)?,
        activity: bridge::to_string(env, &class)?,
        label: bridge::to_string(env, &name)?,
        installed,
        user,
        private,
    };
    Ok((sort_key(env, collator, &app.label)?, app))
}

/// Orders names as the phone's language does.
pub(crate) fn collator<'j>(env: &mut JNIEnv<'j>) -> Result<Obj<'j>> {
    env.call_static_method(
        "java/text/Collator",
        "getInstance",
        "()Ljava/text/Collator;",
        &[],
    )?
    .l()
}

/// Comparing these bytes gives the collator's order.
pub(crate) fn sort_key(env: &mut JNIEnv, collator: &Obj, label: &str) -> Result<Vec<u8>> {
    env.with_local_frame(4, |env| {
        let label = env.new_string(label)?;
        let key = env
            .call_method(
                collator,
                "getCollationKey",
                "(Ljava/lang/String;)Ljava/text/CollationKey;",
                &[(&label).into()],
            )?
            .l()?;
        let bytes = env.call_method(&key, "toByteArray", "()[B", &[])?.l()?;
        env.convert_byte_array(JByteArray::from(bytes))
    })
}

impl Snapshot {
    /// Do not cache failures or misclassify unreadable profiles. Partial lists
    /// can populate the drawer but can never authorize implicit web searches.
    pub fn read(
        &mut self,
        env: &mut JNIEnv,
        ctx: &Obj,
        sdk: i32,
        owner: i32,
        own_package: &str,
    ) -> Result {
        let users = service(env, ctx, "user")?;
        let launcher = service(env, ctx, "launcherapps")?;
        let profiles = env
            .call_method(&users, "getUserProfiles", "()Ljava/util/List;", &[])?
            .l()?;
        let collator = collator(env)?;
        let mut rows = Vec::new();
        self.complete = true;
        for i in 0..size(env, &profiles)? {
            let result = env.with_local_frame(32, |env| -> Result {
                let profile = get(env, &profiles, i)?;
                let Some(user) = profile_id(&bridge::to_string(env, &profile)?) else {
                    self.complete = false;
                    return Ok(());
                };
                let kind = if user == owner {
                    Some(false)
                } else {
                    is_private(env, &launcher, &profile, sdk)?
                };
                let Some(private) = kind else {
                    self.complete = false;
                    return Ok(());
                };
                self.profiles.push(user);
                if private {
                    self.private.push(user);
                }
                let quiet = env
                    .call_method(
                        &users,
                        "isQuietModeEnabled",
                        "(Landroid/os/UserHandle;)Z",
                        &[(&profile).into()],
                    )?
                    .z()?;
                if home_rules::profile_query(true, private, quiet) != 1 {
                    return Ok(());
                }
                let list = env
                    .call_method(
                        &launcher,
                        "getActivityList",
                        "(Ljava/lang/String;Landroid/os/UserHandle;)Ljava/util/List;",
                        &[(&Obj::null()).into(), (&profile).into()],
                    )?
                    .l()?;
                for j in 0..size(env, &list)? {
                    let row = env.with_local_frame(28, |env| {
                        let info = get(env, &list, j)?;
                        entry(env, &info, &collator, user, private)
                    });
                    match row {
                        Ok((key, app)) if app.package != own_package => rows.push((key, app)),
                        Ok(_) => {}
                        Err(e) => {
                            bridge::report(env, "app metadata", Some(&e));
                            self.complete = false;
                        }
                    }
                }
                Ok(())
            });
            if let Err(e) = result {
                bridge::report(env, "profile lookup", Some(&e));
                self.complete = false;
            }
        }
        if !self.profiles.contains(&owner) {
            self.complete = false;
        }
        rows.sort_by(|l, r| l.0.cmp(&r.0));
        self.apps = rows.into_iter().map(|(_, app)| app).collect();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_turn_a_missing_profile_id_into_the_owner() {
        assert_eq!(profile_id("UserHandle{15}"), Some(15));
        for key in ["UserHandle{-1}", "UserHandle{0}x", "", "12"] {
            assert_eq!(profile_id(key), None);
        }
    }
}
