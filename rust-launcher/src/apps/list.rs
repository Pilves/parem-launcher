use super::{App, java_string, service};
use crate::{Obj, Result, bridge, home_rules};
use jni::{
    JNIEnv,
    objects::{JByteArray, JString},
};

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

fn activities<'j>(
    env: &mut JNIEnv<'j>,
    launcher: &Obj,
    package: &Obj,
    profile: &Obj,
) -> Result<Obj<'j>> {
    env.call_method(
        launcher,
        "getActivityList",
        "(Ljava/lang/String;Landroid/os/UserHandle;)Ljava/util/List;",
        &[package.into(), profile.into()],
    )?
    .l()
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
    let choices = activities(env, &launcher, &name, profile)?;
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
    if java_string(env, actual)? != package {
        return Ok(None);
    }
    let class = env
        .call_method(&component, "getClassName", "()Ljava/lang/String;", &[])?
        .l()?;
    Ok(Some(java_string(env, class)?))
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
    // getLabel can return a styled CharSequence. Share its plain String
    // between Rust and the collator within this entry's local frame.
    let label = if name.is_null() {
        env.new_string("")?
    } else {
        JString::from(
            env.call_method(&name, "toString", "()Ljava/lang/String;", &[])?
                .l()?,
        )
    };
    let app = App {
        package: java_string(env, package)?,
        activity: java_string(env, class)?,
        label: env.get_string(&label)?.into(),
        installed,
        user,
        private,
    };
    Ok((collation_bytes(env, collator, &label)?, app))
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
        collation_bytes(env, collator, &label)
    })
}

fn collation_bytes(env: &mut JNIEnv, collator: &Obj, label: &JString) -> Result<Vec<u8>> {
    let key = env
        .call_method(
            collator,
            "getCollationKey",
            "(Ljava/lang/String;)Ljava/text/CollationKey;",
            &[label.into()],
        )?
        .l()?;
    let bytes = env.call_method(&key, "toByteArray", "()[B", &[])?.l()?;
    env.convert_byte_array(JByteArray::from(bytes))
}

// A disabled launcher entry or a temporarily hidden activity is not an
// uninstall. Only the specific missing-package exception confirms absence.
fn uninstalled(env: &mut JNIEnv, launcher: &Obj, profile: &Obj, package: &str) -> Result<bool> {
    let name = env.new_string(package)?;
    let choices = activities(env, launcher, &name, profile)?;
    if choices.is_null() || size(env, &choices)? != 0 {
        return Ok(false);
    }
    // MATCH_DISABLED_COMPONENTS | MATCH_DISABLED_UNTIL_USED_COMPONENTS | MATCH_UNINSTALLED_PACKAGES
    const INCLUDE_INACTIVE: i32 = 0x0200 | 0x8000 | 0x2000;
    match env.call_method(
        launcher,
        "getApplicationInfo",
        "(Ljava/lang/String;ILandroid/os/UserHandle;)Landroid/content/pm/ApplicationInfo;",
        &[(&name).into(), INCLUDE_INACTIVE.into(), profile.into()],
    ) {
        Ok(_) => Ok(false),
        Err(jni::errors::Error::JavaException) => {
            let error = env.exception_occurred()?;
            env.exception_clear()?;
            if !error.is_null()
                && env.is_instance_of(
                    &error,
                    "android/content/pm/PackageManager$NameNotFoundException",
                )?
            {
                Ok(true)
            } else {
                Err(jni::errors::Error::JavaException)
            }
        }
        Err(e) => Err(e),
    }
}

impl Snapshot {
    fn missing(&self, mut prior: Vec<String>, owner: i32) -> Vec<String> {
        if prior.is_empty()
            || !self.complete
            || self.profiles != [owner]
            || !self.private.is_empty()
            || !self.apps.iter().any(|a| a.user == owner && !a.private)
        {
            return Vec::new();
        }
        prior.sort_unstable();
        prior.dedup();
        prior.retain(|p| !self.apps.iter().any(|a| a.package == *p));
        prior
    }

    /// The common case exits before making any system calls. A live negative
    /// answer is usable only for a monitored, unlocked personal Home user.
    pub(super) fn removed(
        &self,
        env: &mut JNIEnv,
        ctx: &Obj,
        sdk: i32,
        owner: i32,
        prior: Vec<String>,
    ) -> Result<Vec<String>> {
        let missing = self.missing(prior, owner);
        if missing.is_empty() {
            return Ok(Vec::new());
        }
        let users = service(env, ctx, "user")?;
        let managed = if sdk >= 33 {
            env.call_method(&users, "isProfile", "()Z", &[])?.z()?
        } else if sdk >= 30 {
            env.call_method(&users, "isManagedProfile", "()Z", &[])?
                .z()?
        } else {
            owner != 0
        };
        let profile = env
            .call_static_method(
                "android/os/Process",
                "myUserHandle",
                "()Landroid/os/UserHandle;",
                &[],
            )?
            .l()?;
        if managed
            || !env.call_method(&users, "isUserUnlocked", "()Z", &[])?.z()?
            || env
                .call_method(
                    &users,
                    "isQuietModeEnabled",
                    "(Landroid/os/UserHandle;)Z",
                    &[(&profile).into()],
                )?
                .z()?
        {
            return Ok(Vec::new());
        }
        let launcher = service(env, ctx, "launcherapps")?;
        let mut removed = Vec::new();
        for package in missing {
            if env.with_local_frame(8, |env| uninstalled(env, &launcher, &profile, &package))? {
                removed.push(package);
            }
        }
        if !removed.is_empty() {
            // Avoid package updates and in-progress restores, including
            // sessions for which the new package name is not known yet.
            let installs = env
                .call_method(
                    &launcher,
                    "getAllPackageInstallerSessions",
                    "()Ljava/util/List;",
                    &[],
                )?
                .l()?;
            let role = service(env, ctx, "role")?;
            let home = env.new_string("android.app.role.HOME")?;
            if installs.is_null()
                || size(env, &installs)? != 0
                || !env
                    .call_method(
                        &role,
                        "isRoleHeld",
                        "(Ljava/lang/String;)Z",
                        &[(&home).into()],
                    )?
                    .z()?
            {
                removed.clear();
            }
        }
        Ok(removed)
    }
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
        // UserManager also lists a Private Space that only the Home app may
        // read, and the list would stay incomplete.
        let profiles = env
            .call_method(&launcher, "getProfiles", "()Ljava/util/List;", &[])?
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
                let list = activities(env, &launcher, &Obj::null(), &profile)?;
                let count = size(env, &list)?;
                rows.reserve(count.max(0) as usize);
                for j in 0..count {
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
    fn live_checks_are_only_needed_once_per_absent_package_in_a_complete_personal_snapshot() {
        let mut snapshot = Snapshot {
            apps: vec![App {
                package: "installed".into(),
                activity: "Renamed".into(),
                ..App::default()
            }],
            profiles: vec![0],
            complete: true,
            ..Snapshot::default()
        };
        let missing = |snapshot: &Snapshot| {
            snapshot.missing(vec!["installed".into(), "gone".into(), "gone".into()], 0)
        };
        assert!(snapshot.missing(Vec::new(), 0).is_empty());
        assert!(snapshot.missing(vec!["installed".into()], 0).is_empty());
        assert_eq!(missing(&snapshot), ["gone"]);
        snapshot.complete = false;
        assert!(missing(&snapshot).is_empty());
        snapshot.complete = true;
        snapshot.profiles.push(10);
        assert!(missing(&snapshot).is_empty());
        snapshot.profiles = vec![10];
        assert!(missing(&snapshot).is_empty());
        snapshot.profiles = vec![0];
        snapshot.private = vec![0];
        assert!(missing(&snapshot).is_empty());
        snapshot.private.clear();
        snapshot.apps.clear();
        assert!(missing(&snapshot).is_empty());
    }

    #[test]
    fn never_turn_a_missing_profile_id_into_the_owner() {
        assert_eq!(profile_id("UserHandle{15}"), Some(15));
        for key in ["UserHandle{-1}", "UserHandle{0}x", "", "12"] {
            assert_eq!(profile_id(key), None);
        }
    }
}
