//! Fetch only requested icons. An icon pack and its drawable data are read
//! off the UI thread, then each view gets its own drawable instance.
use crate::{App, Obj, Page, Result, Ui, bridge, events::WorkerTask};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, WeakRef},
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Condvar, Mutex, OnceLock, Weak},
    time::Duration,
};

const LIMIT: usize = 96;
const BATCH: usize = 8;

#[derive(Default)]
pub(crate) struct Icons {
    stamp: Option<i64>,
    launcher_icons: bool,
    pack: Option<Arc<PackSource>>,
    cache: VecDeque<(Key, GlobalRef)>,
    pending: VecDeque<(Key, Target)>,
    active: Option<Arc<()>>,
    worker: Option<Arc<Worker>>,
}

impl Icons {
    pub(crate) fn is_current(&self) -> bool {
        self.stamp == Some(super::package_stamp())
    }

    fn accepts(&self, enabled: bool, requested: &str, stamp: i64) -> bool {
        // Both stock icons and disabled icons use an empty pack name.
        self.launcher_icons == enabled
            && self.stamp == Some(stamp)
            && self.is_current()
            && self.pack.as_ref().map_or("", |pack| &pack.package) == requested
    }

    pub(super) fn cancel(&mut self) {
        self.active = None;
        self.pending.clear();
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Key {
    package: String,
    activity: String,
    user: i32,
    private: bool,
}

impl From<&App> for Key {
    fn from(app: &App) -> Self {
        Self {
            package: app.package.clone(),
            activity: app.activity.clone(),
            user: app.user,
            private: app.private,
        }
    }
}

// One serial thread across scrolling bursts. Holding the same lock while
// submitting and retiring closes the missed-wakeup race at idle timeout.
#[derive(Default)]
struct Worker {
    inbox: Mutex<Inbox>,
    wake: Condvar,
}
#[derive(Default)]
struct Inbox {
    running: bool,
    tasks: VecDeque<WorkerTask>,
}

impl Worker {
    fn submit(
        &self,
        task: WorkerTask,
        start: impl FnOnce() -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        if !inbox.running {
            start()?;
            inbox.running = true;
        }
        inbox.tasks.push_back(task);
        self.wake.notify_one();
        Ok(())
    }

    fn next(&self, timeout: Duration) -> Option<WorkerTask> {
        let inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        let (mut inbox, _) = self
            .wake
            .wait_timeout_while(inbox, timeout, |q| q.tasks.is_empty())
            .unwrap_or_else(|e| e.into_inner());
        let task = inbox.tasks.pop_front();
        if task.is_none() {
            inbox.running = false;
        }
        task
    }

    fn run(&self, vm: JavaVM) {
        let Ok(mut env) = vm.attach_current_thread() else {
            let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
            *inbox = Inbox::default();
            return;
        };
        while let Some(task) = self.next(Duration::from_secs(2)) {
            let result = env.with_local_frame(16, |env| -> Result {
                task(env);
                Ok(())
            });
            if let Err(error) = result {
                bridge::report(&mut env, "icon batch", Some(&error));
            }
        }
    }
}

// The first requested personal icon indexes its pack. Other rows reuse
// the index (or the failed attempt) without a second UI pass.
#[derive(Default)]
struct PackSource {
    package: String,
    loaded: OnceLock<Option<Pack>>,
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
        if !names.contains_key(package) {
            names.insert(package.to_owned(), drawable.clone());
        }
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
            if super::java_string(env, tag)? != "item" {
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
                super::java_string(env, attr)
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
        // A refresh drops screen callbacks even if the package stamp stays
        // the same. Invalidate those jobs, keeping the worker and warm cache.
        self.state.icons.cancel();
        let enabled = self.boolean("SHOW_ICONS", false);
        let name = if enabled {
            self.string("ICON_PACK_PACKAGE")
        } else {
            String::new()
        };
        let stamp = super::package_stamp();
        if self.state.icons.accepts(enabled, &name, stamp) {
            return Ok(());
        }
        self.state.icons = Icons {
            stamp: Some(stamp),
            launcher_icons: enabled,
            pack: (!name.is_empty()).then(|| {
                Arc::new(PackSource {
                    package: name,
                    ..Default::default()
                })
            }),
            worker: self.state.icons.worker.take(),
            ..Default::default()
        };
        Ok(())
    }
}

fn packed<'j>(
    env: &mut JNIEnv<'j>,
    ctx: &Obj,
    source: &PackSource,
    key: &Key,
) -> Result<Option<Obj<'j>>> {
    let Some(pack) = source.loaded.get_or_init(|| {
        pack(env, ctx, &source.package)
            .map(Some)
            .unwrap_or_else(|_| {
                let _ = env.exception_clear();
                None
            })
    }) else {
        return Ok(None);
    };
    let path = format!("{}/{}", key.package, key.activity);
    let Some(name) = pack
        .names
        .get(&path)
        .or_else(|| pack.names.get(&key.package))
    else {
        return Ok(None);
    };
    let value = env.new_string(name)?;
    let ty = env.new_string("drawable")?;
    let package = env.new_string(&source.package)?;
    let id = env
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
    let drawable = env
        .call_method(
            &pack.resources,
            "getDrawable",
            "(ILandroid/content/res/Resources$Theme;)Landroid/graphics/drawable/Drawable;",
            &[id.into(), (&Obj::null()).into()],
        )?
        .l()?;
    Ok((!drawable.is_null()).then_some(drawable))
}

fn system<'j>(env: &mut JNIEnv<'j>, ctx: &Obj, owner: i32, key: &Key) -> Result<Obj<'j>> {
    let package = env.new_string(&key.package)?;
    let activity = env.new_string(&key.activity)?;
    let component = env.new_object(
        "android/content/ComponentName",
        "(Ljava/lang/String;Ljava/lang/String;)V",
        &[(&package).into(), (&activity).into()],
    )?;
    if key.user == owner {
        let pm = env
            .call_method(
                ctx,
                "getPackageManager",
                "()Landroid/content/pm/PackageManager;",
                &[],
            )?
            .l()?;
        let icon = env.call_method(
            &pm,
            "getActivityIcon",
            "(Landroid/content/ComponentName;)Landroid/graphics/drawable/Drawable;",
            &[(&component).into()],
        );
        match icon {
            Ok(icon) => return icon.l(),
            // An archived app has no activity. LauncherApps still has its icon.
            Err(_) => env.exception_clear()?,
        }
    }
    let uid = key
        .user
        .checked_mul(100_000)
        .filter(|n| *n >= 0)
        .ok_or(jni::errors::Error::NullPtr("invalid user"))?;
    let profile = env
        .call_static_method(
            "android/os/UserHandle",
            "getUserHandleForUid",
            "(I)Landroid/os/UserHandle;",
            &[uid.into()],
        )?
        .l()?;
    if key.private {
        let users = super::service(env, ctx, "user")?;
        if env
            .call_method(
                &users,
                "isQuietModeEnabled",
                "(Landroid/os/UserHandle;)Z",
                &[(&profile).into()],
            )?
            .z()?
        {
            return Ok(Obj::null());
        }
    }
    let launcher = super::service(env, ctx, "launcherapps")?;
    let action = env.new_string("android.intent.action.MAIN")?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[(&action).into()],
    )?;
    env.call_method(
        &intent,
        "setComponent",
        "(Landroid/content/ComponentName;)Landroid/content/Intent;",
        &[(&component).into()],
    )?;
    let info = env.call_method(
        &launcher, "resolveActivity",
        "(Landroid/content/Intent;Landroid/os/UserHandle;)Landroid/content/pm/LauncherActivityInfo;",
        &[(&intent).into(), (&profile).into()],
    )?.l()?;
    if info.is_null() {
        return Ok(Obj::null());
    }
    env.call_method(
        &info,
        "getBadgedIcon",
        "(I)Landroid/graphics/drawable/Drawable;",
        &[0.into()],
    )?
    .l()
}

// Some third-party drawables cannot make a ConstantState. Pass those to
// exactly one view and never put them into the shared cache.
enum Loaded {
    State(GlobalRef),
    Single(GlobalRef),
}

fn load(
    env: &mut JNIEnv,
    ctx: &Obj,
    owner: i32,
    key: &Key,
    pack: Option<&PackSource>,
) -> Result<Option<Loaded>> {
    let mut icon = None;
    if key.user == owner
        && let Some(pack) = pack
    {
        match packed(env, ctx, pack, key) {
            Ok(drawable) => icon = drawable,
            Err(_) => env.exception_clear()?,
        }
    }
    let drawable = match icon {
        Some(icon) => icon,
        None => system(env, ctx, owner, key)?,
    };
    if drawable.is_null() {
        return Ok(None);
    }
    let state = env
        .call_method(
            &drawable,
            "getConstantState",
            "()Landroid/graphics/drawable/Drawable$ConstantState;",
            &[],
        )?
        .l()?;
    Ok(Some(if state.is_null() {
        Loaded::Single(env.new_global_ref(drawable)?)
    } else {
        Loaded::State(env.new_global_ref(state)?)
    }))
}

// Home labels are constructed once per screen. ListView and graph images
// can be replaced while their load runs, including by a non-app row which
// clears the image. Only the exact installed placeholder may be replaced.
struct Target {
    view: WeakRef,
    placeholder: Option<WeakRef>,
}

impl Target {
    fn current<'j>(&self, env: &mut JNIEnv<'j>) -> Result<Option<Obj<'j>>> {
        let Some(view) = self.view.upgrade_local(env)? else {
            return Ok(None);
        };
        if let Some(marker) = &self.placeholder {
            let actual = env
                .call_method(
                    &view,
                    "getDrawable",
                    "()Landroid/graphics/drawable/Drawable;",
                    &[],
                )?
                .l()?;
            let shown = !actual.is_null() && marker.is_same_object(env, &actual)?;
            env.delete_local_ref(actual)?;
            if !shown {
                env.delete_local_ref(view)?;
                return Ok(None);
            }
        }
        Ok(Some(view))
    }
}

fn fresh<'j>(env: &mut JNIEnv<'j>, state: &GlobalRef) -> Result<Obj<'j>> {
    env.call_method(
        state,
        "newDrawable",
        "()Landroid/graphics/drawable/Drawable;",
        &[],
    )?
    .l()
}

fn eligible(key: &Key, state: &crate::State) -> bool {
    !key.private
        || (state.resumed
            && state.page == Page::Drawer
            && key.user != state.user
            && state.private_users.contains(&key.user))
}

fn valid(ticket: &Weak<()>, stamp: i64) -> bool {
    ticket.strong_count() > 0 && stamp == super::package_stamp()
}

impl<'j> Ui<'_, 'j> {
    fn cached(&mut self, key: &Key) -> Result<Option<Obj<'j>>> {
        let cache = &mut self.state.icons.cache;
        if let Some(index) = cache.iter().position(|(id, _)| id == key)
            && let Some(entry) = cache.remove(index)
        {
            let Ok(drawable) = fresh(self.env, &entry.1) else {
                self.env.exception_clear()?;
                return Ok(None);
            };
            cache.push_back(entry);
            return Ok(Some(drawable));
        }
        Ok(None)
    }

    fn set_icon(&mut self, view: &Obj, text: bool, icon: &Obj) -> Result {
        if !text {
            return self
                .env
                .call_method(
                    view,
                    "setImageDrawable",
                    "(Landroid/graphics/drawable/Drawable;)V",
                    &[icon.into()],
                )?
                .v();
        }
        let edge = self.dp(20);
        self.env.call_method(
            icon,
            "setBounds",
            "(IIII)V",
            &[0.into(), 0.into(), edge.into(), edge.into()],
        )?;
        let empty = Obj::null();
        self.env.call_method(view, "setCompoundDrawablesRelative", "(Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;)V", &[icon.into(), (&empty).into(), (&empty).into(), (&empty).into()])?.v()
    }

    fn bind_icon(&mut self, view: &Obj, text: bool, app: &App) -> Result {
        if !self.state.icons.is_current() {
            self.prepare_icons()?;
        }
        let key = Key::from(app);
        if !eligible(&key, self.state) {
            if !text {
                self.set_icon(view, false, &Obj::null())?;
            }
            return Ok(());
        }
        if let Some(icon) = self.cached(&key)? {
            return self.set_icon(view, text, &icon);
        }
        // Keep Home's two-line width and row height stable from measurement.
        let empty = self.env.new_object(
            "android/graphics/drawable/ColorDrawable",
            "(I)V",
            &[0.into()],
        )?;
        self.set_icon(view, text, &empty)?;
        let Some(view) = self.env.new_weak_ref(view)? else {
            return Ok(());
        };
        let placeholder = if text {
            None
        } else {
            let Some(marker) = self.env.new_weak_ref(&empty)? else {
                return Ok(());
            };
            Some(marker)
        };
        let icons = &mut self.state.icons;
        // A slow provider plus a fast fling must not leave an unbounded
        // trail of JNI references to recycled views behind the active batch.
        if !icons.pending.is_empty() && icons.pending.len().is_multiple_of(LIMIT) {
            icons.pending.retain(|(_, target)| {
                self.env
                    .with_local_frame(4, |env| target.current(env).map(|view| view.is_some()))
                    .unwrap_or_else(|_| {
                        let _ = self.env.exception_clear();
                        false
                    })
            });
        }
        icons.pending.push_back((key, Target { view, placeholder }));
        if icons.active.is_some() {
            return Ok(());
        }
        let ticket = Arc::downgrade(icons.active.insert(Arc::new(())));
        let stamp = super::package_stamp();
        // Let this layout bind its remaining rows before starting the batch.
        let scheduled = self.screen(|ui| ui.after(0, move |ui| ui.next_icons(&ticket, stamp)));
        if scheduled.is_err() {
            self.state.icons.cancel();
        }
        scheduled
    }

    fn next_icons(&mut self, ticket: &Weak<()>, stamp: i64) -> Result {
        if !valid(ticket, stamp) {
            return Ok(());
        }
        let mut batch = Vec::new();
        while batch.len() < BATCH
            && let Some((key, target)) = self.state.icons.pending.pop_front()
        {
            if !eligible(&key, self.state) {
                continue;
            }
            let view = match target.current(self.env) {
                Ok(Some(view)) => view,
                Ok(None) => continue,
                Err(_) => {
                    self.env.exception_clear()?;
                    continue;
                }
            };
            // Cache hits keep looping on this callback, so free each row's
            // references instead of holding them until it returns.
            if let Some(icon) = self.cached(&key)? {
                if self
                    .set_icon(&view, target.placeholder.is_none(), &icon)
                    .is_err()
                {
                    self.env.exception_clear()?;
                }
                self.env.delete_local_ref(icon)?;
                self.env.delete_local_ref(view)?;
                continue;
            }
            self.env.delete_local_ref(view)?;
            batch.push((key, target));
        }
        if batch.is_empty() {
            self.state.icons.active = None;
            return Ok(());
        }
        let keys: Vec<_> = batch.iter().map(|(key, _)| key.clone()).collect();
        let owner = self.state.user;
        let pack = self.state.icons.pack.clone();
        let worker = self.state.icons.worker.get_or_insert_default().clone();
        let reading = ticket.clone();
        let delivery = ticket.clone();
        let started = self.dispatch_work(
            move |env, ctx| {
                let mut loaded = Vec::with_capacity(keys.len());
                for (i, key) in keys.iter().enumerate() {
                    if !valid(&reading, stamp) {
                        break;
                    }
                    // A shortcut and its app can both be visible.
                    if !key.private
                        && let Some(previous) = keys[..i].iter().position(|k| k == key)
                        && let Some(Some(Loaded::State(state))) = loaded.get(previous)
                    {
                        loaded.push(Some(Loaded::State(state.clone())));
                        continue;
                    }
                    // A missing component must not suppress the other rows.
                    let icon = env
                        .with_local_frame(32, |env| load(env, ctx, owner, key, pack.as_deref()))
                        .unwrap_or_else(|_| {
                            let _ = env.exception_clear();
                            None
                        });
                    loaded.push(icon);
                }
                Ok(loaded)
            },
            move |ui, loaded| {
                if !valid(&delivery, stamp) {
                    return Ok(());
                }
                for ((key, target), icon) in batch.iter().zip(loaded) {
                    if let Some(icon) = icon
                        && eligible(key, ui.state)
                        && ui.deliver_icon(key, target, icon).is_err()
                    {
                        ui.env.exception_clear()?;
                    }
                }
                ui.next_icons(&delivery, stamp)
            },
            |vm, task| {
                worker.submit(task, || {
                    let runner = worker.clone();
                    std::thread::Builder::new()
                        .name("Parem icons".into())
                        .spawn(move || runner.run(vm))
                        .map(|_| ())
                })
            },
        );
        if started.is_err() {
            self.state.icons.cancel();
        }
        started
    }

    fn deliver_icon(&mut self, key: &Key, target: &Target, loaded: Loaded) -> Result {
        if let Loaded::State(ref state) = loaded
            && !key.private
        {
            let cache = &mut self.state.icons.cache;
            cache.retain(|(old, _)| old != key);
            cache.push_back((key.clone(), state.clone()));
            if cache.len() > LIMIT {
                cache.pop_front();
            }
        }
        let Some(view) = target.current(self.env)? else {
            return Ok(());
        };
        let text = target.placeholder.is_none();
        match loaded {
            Loaded::State(state) => {
                let icon = fresh(self.env, &state)?;
                self.set_icon(&view, text, &icon)
            }
            Loaded::Single(icon) => self.set_icon(&view, text, icon.as_obj()),
        }
    }

    pub(crate) fn text_icon(&mut self, text: &Obj, app: &App) -> Result {
        self.env.call_method(
            text,
            "setCompoundDrawablePadding",
            "(I)V",
            &[self.dp(8).into()],
        )?;
        self.bind_icon(text, true, app)
    }

    pub fn icon(&mut self, image: &Obj, app: &App) -> Result {
        if self.bind_icon(image, false, app).is_err() {
            self.env.exception_clear()?;
            self.set_icon(image, false, &Obj::null())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_a_screen_or_changing_packages_rejects_late_batches() {
        let stamp = super::super::package_stamp();
        let mut icons = Icons {
            stamp: Some(stamp),
            worker: Some(Arc::default()),
            ..Default::default()
        };
        let old = Arc::downgrade(icons.active.insert(Arc::new(())));
        assert!(valid(&old, stamp));
        assert!(!valid(&old, stamp.wrapping_sub(1)));
        icons.cancel();
        assert!(icons.accepts(false, "", stamp));
        assert!(icons.worker.is_some());
        let new = Arc::downgrade(icons.active.insert(Arc::new(())));
        assert!(!valid(&old, stamp));
        assert!(valid(&new, stamp));
        drop(icons);
        assert!(!valid(&new, stamp));
    }

    #[test]
    fn disabling_stock_icons_releases_the_cache_even_when_the_pack_name_stays_empty() {
        let stamp = super::super::package_stamp();
        let icons = Icons {
            launcher_icons: true,
            stamp: Some(stamp),
            ..Default::default()
        };
        assert!(icons.accepts(true, "", stamp));
        assert!(!icons.accepts(false, "", stamp));
    }

    #[test]
    fn private_icons_are_only_deliverable_to_the_live_drawer_profile() {
        let app = App {
            package: "org.app".into(),
            activity: "Main".into(),
            user: 11,
            private: true,
            ..App::default()
        };
        let key = Key::from(&app);
        let mut state = crate::State {
            page: Page::Drawer,
            resumed: true,
            private_users: vec![11],
            ..Default::default()
        };
        assert!(eligible(&key, &state));
        state.resumed = false;
        assert!(!eligible(&key, &state));
        state.resumed = true;
        state.page = Page::Hidden;
        assert!(!eligible(&key, &state));
        state.page = Page::Drawer;
        state.private_users.clear();
        assert!(!eligible(&key, &state));
        let mut public = app;
        public.private = false;
        assert!(Key::from(&public) != key);
        let work = Key::from(&public);
        public.user = 0;
        assert!(Key::from(&public) != work);
    }

    fn job() -> WorkerTask {
        Box::new(|_| {})
    }

    #[test]
    fn scrolling_reuses_the_worker_and_restarts_after_idle_or_spawn_failure() {
        let worker = Worker::default();
        assert!(
            worker
                .submit(job(), || Err(std::io::Error::other("busy")))
                .is_err()
        );
        let mut starts = 0;
        for _ in 0..2 {
            worker
                .submit(job(), || {
                    starts += 1;
                    Ok(())
                })
                .unwrap();
        }
        assert_eq!(starts, 1);
        assert!(worker.next(Duration::ZERO).is_some());
        assert!(worker.next(Duration::ZERO).is_some());
        assert!(worker.next(Duration::ZERO).is_none());
        worker
            .submit(job(), || {
                starts += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(starts, 2);
        assert!(worker.next(Duration::ZERO).is_some());
    }

    #[test]
    fn racing_submit_and_idle_exit_cannot_strand_a_request() {
        let worker = Worker::default();
        worker.submit(job(), || Ok(())).unwrap();
        assert!(worker.next(Duration::ZERO).is_some());
        std::thread::scope(|scope| {
            let old = scope.spawn(|| worker.next(Duration::ZERO));
            let mut restarted = false;
            worker
                .submit(job(), || {
                    restarted = true;
                    Ok(())
                })
                .unwrap();
            let taken = old.join().unwrap().is_some();
            assert_ne!(taken, restarted);
            assert_eq!(worker.next(Duration::ZERO).is_some(), restarted);
        });
    }

    #[test]
    fn icon_pack_must_match_name_and_package_snapshot() {
        let stamp = super::super::package_stamp();
        let old = stamp.wrapping_sub(1);
        let icons = Icons {
            launcher_icons: true,
            pack: Some(Arc::new(PackSource {
                package: "pack".into(),
                ..Default::default()
            })),
            stamp: Some(stamp),
            ..Default::default()
        };
        assert!(icons.accepts(true, "pack", stamp));
        assert!(!icons.accepts(true, "replaced", stamp));
        assert!(!icons.accepts(true, "pack", old));
        let obsolete = Icons {
            stamp: Some(old),
            ..icons
        };
        assert!(!obsolete.accepts(true, "pack", old));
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
