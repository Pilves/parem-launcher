use super::{App, java_string, service, user_handle};
use crate::{Obj, Result, bridge, home::HomeCandidate, home_rules};
use jni::{
    JNIEnv,
    objects::{JByteArray, JString},
};

#[derive(Default)]
pub(super) struct Snapshot {
    pub apps: Vec<App>,
    pub profiles: Vec<i32>,
    pub private: Vec<i32>,
    pub clones: Vec<i32>,
    pub complete: bool,
}

enum Profile {
    /// A work profile, or any profile before Android 15 names the kinds.
    Work,
    Clone,
    Private,
}

pub(crate) fn profile_id(key: &str) -> Option<i32> {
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

fn profile_kind(
    env: &mut JNIEnv,
    launcher: &Obj,
    profile: &Obj,
    sdk: i32,
) -> Result<Option<Profile>> {
    if sdk < 35 {
        return Ok(Some(Profile::Work));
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
    let private = env
        .call_method(
            &kind,
            "equals",
            "(Ljava/lang/Object;)Z",
            &[(&private).into()],
        )?
        .z()?;
    Ok(Some(if private {
        Profile::Private
    } else if java_string(env, kind)? == "android.os.usertype.profile.CLONE" {
        Profile::Clone
    } else {
        Profile::Work
    }))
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
    const FLAG_EXTERNAL_STORAGE: i32 = 1 << 18;
    let details = env
        .call_method(
            info,
            "getApplicationInfo",
            "()Landroid/content/pm/ApplicationInfo;",
            &[],
        )?
        .l()?;
    let flags = env.get_field(&details, "flags", "I")?.i()?;
    let app = App {
        package: java_string(env, package)?,
        activity: java_string(env, class)?,
        label: env.get_string(&label)?.into(),
        installed,
        user,
        private,
        external: flags & FLAG_EXTERNAL_STORAGE != 0,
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
// uninstall. The specific missing-package exception confirms absence. So does
// an answer that the package is not installed in this profile: Android 11 to 15
// give that one while another profile still has the app.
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
        Ok(info) => {
            const FLAG_INSTALLED: i32 = 1 << 23;
            let info = info.l()?;
            Ok(!info.is_null() && env.get_field(&info, "flags", "I")?.i()? & FLAG_INSTALLED == 0)
        }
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

// Whatever Android answers for a locked or paused profile, its apps are not gone.
fn readable(env: &mut JNIEnv, users: &Obj, profile: &Obj) -> Result<bool> {
    let unlocked = env
        .call_method(
            users,
            "isUserUnlocked",
            "(Landroid/os/UserHandle;)Z",
            &[profile.into()],
        )?
        .z()?;
    let quiet = env
        .call_method(
            users,
            "isQuietModeEnabled",
            "(Landroid/os/UserHandle;)Z",
            &[profile.into()],
        )?
        .z()?;
    Ok(unlocked && !quiet)
}

impl Snapshot {
    /// The apps listed before that this complete list lacks. Each one counts
    /// only for its own profile. A profile that is absent as a whole may just
    /// be switched off.
    fn missing(&self, mut seen: Vec<HomeCandidate>, owner: i32) -> Vec<HomeCandidate> {
        if !self.complete || !self.apps.iter().any(|a| a.user == owner && !a.private) {
            return Vec::new();
        }
        seen.retain(|app| {
            self.profiles.contains(&app.user)
                && !self.private.contains(&app.user)
                && !self
                    .apps
                    .iter()
                    .any(|a| a.user == app.user && a.package == app.package)
        });
        seen
    }

    /// The common case exits before making any system calls. A live negative
    /// answer is usable only for the Home app and an unlocked profile.
    pub(super) fn removed(
        &self,
        env: &mut JNIEnv,
        ctx: &Obj,
        sdk: i32,
        owner: i32,
        seen: Vec<HomeCandidate>,
    ) -> Result<Vec<HomeCandidate>> {
        let missing = self.missing(seen, owner);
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
        if managed {
            return Ok(Vec::new());
        }
        let launcher = service(env, ctx, "launcherapps")?;
        let mut removed = Vec::new();
        for app in missing {
            let gone = env.with_local_frame(16, |env| -> Result<bool> {
                let profile = user_handle(env, app.user)?;
                Ok(readable(env, &users, &profile)?
                    && uninstalled(env, &launcher, &profile, &app.package)?)
            })?;
            if gone {
                removed.push(app);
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
                let mut private = false;
                if user != owner {
                    match profile_kind(env, &launcher, &profile, sdk)? {
                        Some(Profile::Work) => {}
                        Some(Profile::Clone) => self.clones.push(user),
                        Some(Profile::Private) => {
                            private = true;
                            self.private.push(user);
                        }
                        None => {
                            self.complete = false;
                            return Ok(());
                        }
                    }
                }
                self.profiles.push(user);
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
    fn an_app_is_only_missing_from_its_own_profile_in_a_complete_list() {
        let app = |package: &str, user, private| App {
            package: package.into(),
            activity: "Renamed".into(),
            user,
            private,
            ..App::default()
        };
        let seen = |package: &str, user| HomeCandidate {
            package: package.into(),
            user,
        };
        // A work copy or a copy in an open Private Space does not keep the
        // personal shortcut alive, and the other way round.
        let mut snapshot = Snapshot {
            apps: vec![
                app("mail", 0, false),
                app("notes", 10, false),
                app("notes", 11, true),
            ],
            profiles: vec![0, 10, 11],
            private: vec![11],
            complete: true,
            ..Snapshot::default()
        };
        let missing = |snapshot: &Snapshot| {
            let before = [("mail", 0), ("mail", 10), ("notes", 0), ("notes", 10)];
            snapshot.missing(before.map(|(p, user)| seen(p, user)).into(), 0)
        };
        assert!(snapshot.missing(Vec::new(), 0).is_empty());
        assert_eq!(missing(&snapshot), [seen("mail", 10), seen("notes", 0)]);
        // A locked Private Space lists nothing and changes nothing.
        snapshot.apps.pop();
        assert_eq!(missing(&snapshot), [seen("mail", 10), seen("notes", 0)]);
        // A profile that is absent as a whole can come back.
        snapshot.profiles = vec![0];
        snapshot.apps.pop();
        assert_eq!(missing(&snapshot), [seen("notes", 0)]);
        snapshot.complete = false;
        assert!(missing(&snapshot).is_empty());
        snapshot.complete = true;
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
