use super::store::{MAX_HEIGHT, MIN_HEIGHT};
use super::{Store, delete, host, picker, profile, provider_name};
use crate::{MATCH, Obj, Page, Result, Ui, apps, home};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JObject, JValue},
};
use std::cell::Cell;

const FRAME: i32 = 3010;
const CONTENT: i32 = 3040;
const HANDLE: i32 = 24;
pub(super) struct Cached {
    pub(super) view: GlobalRef,
    key: ViewKey,
    scan: u64,
    dimensions: (i32, i32),
}

// Scanning the app list again (for instance after unlocking a profile)
// does not change installed packages. Without a working package monitor,
// keep the conservative behaviour of rebuilding after every scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Packages {
    Monitored(i64),
    Unmonitored(u64),
}

impl Packages {
    fn at(stamp: i64, monitored: bool, scan: u64) -> Self {
        if monitored {
            Self::Monitored(stamp)
        } else {
            Self::Unmonitored(scan)
        }
    }

    fn current(ui: &Ui) -> Self {
        Self::at(
            apps::package_stamp(),
            ui.state.monitor.is_some(),
            ui.state.app_generation,
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
struct ViewKey {
    component: String,
    profile: i32,
    packages: Packages,
    configuration: i32,
}

impl ViewKey {
    fn reusable(&self, next: &Self, showed_error: bool) -> bool {
        !showed_error && self == next
    }

    fn checked_for_scan(
        &self,
        observed: u64,
        scan: u64,
        owner: i32,
        packages: Packages,
        config: i32,
    ) -> bool {
        observed == scan
            && self.profile == owner
            && matches!(packages, Packages::Monitored(_))
            && self.packages == packages
            && self.configuration == config
    }
}

pub(crate) fn render<'j>(ui: &mut Ui<'_, 'j>) -> Result<Obj<'j>> {
    let column = ui.column()?;
    let store = Store::read(ui);
    // Persist the legacy ID before fetching its provider, even if the manager
    // throws. A later removal must not be resurrected by the old key.
    if ui.has("WIDGET_ID") {
        store.save(ui)?;
    }
    ui.state
        .widgets
        .views
        .retain(|id, _| store.ids.contains(id));
    // A provider reply can race the first layout. In either order we
    // report only an actual, positive wrapper width to Android.
    ui.state.widgets.width_dp = 0;
    for (index, &id) in store.ids.iter().enumerate() {
        let frame = ui.view("android/widget/FrameLayout")?;
        let frame_id = FRAME + index as i32;
        ui.set_id(&frame, frame_id)?;
        let height = store.height(id);
        let content = ui.view("android/widget/FrameLayout")?;
        ui.set_id(&content, CONTENT + index as i32)?;
        ui.add(&frame, &content, MATCH, MATCH)?;
        resize_handle(ui, &frame, frame_id, id, height)?;
        ui.add(&column, &frame, MATCH, ui.dp(height))?;
    }
    // A previous page's screen-scoped query was cancelled during navigation.
    ui.state.widgets.loading = false;
    if ui.state.started {
        refresh(ui)?;
    }
    ui.scroll(&column)
}

fn size_changed(last: Option<(i32, i32)>, width: i32, height: i32) -> bool {
    width > 0 && height > 0 && last != Some((width, height))
}

pub(crate) fn measure_width(ui: &mut Ui) -> Result {
    let first = ui.find(CONTENT)?;
    if first.is_null() {
        return Ok(());
    }
    let pixels = ui.env.call_method(&first, "getWidth", "()I", &[])?.i()?;
    let width = (pixels as f32 / ui.state.density) as i32;
    if width <= 0 || width == ui.state.widgets.width_dp {
        return Ok(());
    }
    ui.state.widgets.width_dp = width;
    let store = Store::read(ui);
    for (index, &id) in store.ids.iter().enumerate() {
        let height = store.height(id);
        let Some(cached) = ui.state.widgets.views.get(&id) else {
            continue;
        };
        if !size_changed(Some(cached.dimensions), width, height) {
            continue;
        }
        let view = cached.view.clone();
        let parent = ui
            .env
            .call_method(&view, "getParent", "()Landroid/view/ViewParent;", &[])?
            .l()?;
        let container = ui.find(CONTENT + index as i32)?;
        // A retained view on a previous screen still needs provider/profile
        // validation. Only resize widgets already attached to this screen.
        if !parent.is_null() && ui.env.is_same_object(&parent, &container)? {
            if let Err(error) = update_size(ui, view.as_obj(), width, height) {
                crate::bridge::report(ui.env, "resize widget", Some(&error));
                continue;
            }
            if let Some(cached) = ui.state.widgets.views.get_mut(&id) {
                cached.dimensions = (width, height);
            }
        }
    }
    Ok(())
}

struct Provider {
    info: GlobalRef,
    component: String,
    profile: i32,
}

fn providers(env: &mut JNIEnv, context: &Obj, ids: &[i32]) -> Result<Vec<Option<Provider>>> {
    let manager = env
        .call_static_method(
            "android/appwidget/AppWidgetManager",
            "getInstance",
            "(Landroid/content/Context;)Landroid/appwidget/AppWidgetManager;",
            &[context.into()],
        )?
        .l()?;
    let mut entries = Vec::with_capacity(ids.len());
    for id in ids {
        let queried: Result<Option<Provider>> = env.with_local_frame(12, |env| {
            let item = env
                .call_method(
                    &manager,
                    "getAppWidgetInfo",
                    "(I)Landroid/appwidget/AppWidgetProviderInfo;",
                    &[(*id).into()],
                )?
                .l()?;
            if item.is_null() {
                return Ok(None);
            }
            let owner = profile(env, &item)?;
            let Some(profile) = profile_id(&crate::bridge::to_string(env, &owner)?) else {
                return Ok(None);
            };
            Ok(Some(Provider {
                info: env.new_global_ref(&item)?,
                component: provider_name(env, &item)?,
                profile,
            }))
        });
        entries.push(match queried {
            Ok(data) => data,
            Err(_) => {
                env.exception_clear()?;
                None
            }
        });
    }
    Ok(entries)
}

#[derive(Debug, PartialEq, Eq)]
enum ProviderReply {
    Ignore,
    Refresh,
    Attach,
}

fn provider_reply(active: bool, queried: u64, current: u64, same_providers: bool) -> ProviderReply {
    if !active {
        ProviderReply::Ignore
    } else if queried != current || !same_providers {
        ProviderReply::Refresh
    } else {
        ProviderReply::Attach
    }
}

fn configuration(ui: &mut Ui) -> Result<i32> {
    let resources = ui
        .env
        .call_method(
            ui.activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let config = ui
        .env
        .call_method(
            resources,
            "getConfiguration",
            "()Landroid/content/res/Configuration;",
            &[],
        )?
        .l()?;
    ui.env.call_method(config, "hashCode", "()I", &[])?.i()
}

// If the first provider query beat the app scan, a healthy owner widget is
// independent of the discovered work profiles. Never skip a resume, a new
// screen, a provider change, or a retry for an unavailable widget.
pub(super) fn profiles_ready(ui: &mut Ui) -> Result {
    if ui.state.widgets.loading {
        return Ok(());
    }
    let ids = Store::read(ui).ids;
    if ids.is_empty() {
        return Ok(());
    }
    if ui.state.apps_ready
        && !ui.state.private_users.contains(&ui.state.user)
        && checked_personal_widgets(ui, &ids).unwrap_or_else(|error| {
            crate::bridge::report(ui.env, "check widget", Some(&error));
            false
        })
    {
        return Ok(());
    }
    query(ui, ids)
}

fn checked_personal_widgets(ui: &mut Ui, ids: &[i32]) -> Result<bool> {
    let packages = Packages::current(ui);
    if ui.state.widgets.views.len() != ids.len() {
        return Ok(false);
    }
    let configuration = configuration(ui)?;
    for (index, id) in ids.iter().enumerate() {
        let Some(cached) = ui.state.widgets.views.get(id) else {
            return Ok(false);
        };
        if !cached.key.checked_for_scan(
            cached.scan,
            ui.state.app_generation,
            ui.state.user,
            packages,
            configuration,
        ) || ui.env.get_field(&cached.view, "showedError", "Z")?.z()?
        {
            return Ok(false);
        }
        let parent = ui
            .env
            .call_method(
                &cached.view,
                "getParent",
                "()Landroid/view/ViewParent;",
                &[],
            )?
            .l()?;
        let container = ui.find(CONTENT + index as i32)?;
        if parent.is_null() || !ui.env.is_same_object(&parent, &container)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Only the Android host-view work runs on the main thread. A package change,
/// user switch or edit can invalidate a result while the provider IPC runs.
pub(super) fn refresh(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Home || ui.state.widgets.loading {
        return Ok(());
    }
    let ids = Store::read(ui).ids;
    if ids.is_empty() {
        return Ok(());
    }
    query(ui, ids)
}

fn query(ui: &mut Ui, ids: Vec<i32>) -> Result {
    let request = ids.clone();
    let generation = ui.state.app_generation;
    let packages = Packages::current(ui);
    let providers_at_start = ui.state.widgets.provider_generation;
    ui.background_work(
        move |env, ctx| match providers(env, ctx, &request) {
            Ok(data) => Ok(data),
            Err(_) => {
                env.exception_clear()?;
                Ok(request.iter().map(|_| None).collect())
            }
        },
        move |ui, data| {
            ui.state.widgets.loading = false;
            let mut store = Store::read(ui);
            // Avoid tagging an old provider with a new package generation.
            // A refresh requested mid-query was coalesced by the loading guard.
            match provider_reply(
                ui.state.started && ui.state.page == Page::Home,
                generation,
                ui.state.app_generation,
                store.ids == ids
                    && providers_at_start == ui.state.widgets.provider_generation
                    && packages == Packages::current(ui),
            ) {
                ProviderReply::Ignore => return Ok(()),
                ProviderReply::Refresh => return refresh(ui),
                ProviderReply::Attach => {}
            }
            let configuration = configuration(ui)?;
            let mut changed = false;
            for (index, (&id, provider)) in ids.iter().zip(data).enumerate() {
                let container = ui.find(CONTENT + index as i32)?;
                if container.is_null() {
                    continue;
                }
                let height = store.height(id);
                if let Some(provider) = provider {
                    match attach(
                        ui,
                        &container,
                        provider,
                        id,
                        height,
                        packages,
                        configuration,
                    ) {
                        Ok(component) => {
                            changed |= store.remember(id, component);
                            continue;
                        }
                        Err(e) => crate::bridge::report(ui.env, "attach widget", Some(&e)),
                    }
                }
                // Inaccessible work profiles and missing providers are recoverable.
                ui.state.widgets.views.remove(&id);
                // Keep an existing placeholder under the user's finger. Replacing
                // it also leaves an extra click binding for every failed lookup.
                let old = ui
                    .env
                    .call_method(
                        &container,
                        "getChildAt",
                        "(I)Landroid/view/View;",
                        &[0.into()],
                    )?
                    .l()?;
                if !old.is_null() && ui.env.is_instance_of(&old, "android/widget/TextView")? {
                    continue;
                }
                ui.clear(&container)?;
                let label = ui.s("widget_unavailable");
                let placeholder = ui.text(&label, 16.)?;
                ui.gravity(&placeholder, 17)?;
                ui.on_click(&placeholder, move |ui| options(ui, id))?;
                ui.add(&container, &placeholder, MATCH, MATCH)?;
            }
            if changed {
                store.save(ui)?;
            }
            Ok(())
        },
    )?;
    // A worker startup failure must leave the next resume free to retry.
    ui.state.widgets.loading = true;
    Ok(())
}

fn profile_id(user: &str) -> Option<i32> {
    user.strip_prefix("UserHandle{")?
        .strip_suffix('}')?
        .parse()
        .ok()
}

fn allowed_profile(user: i32, owner: i32, profiles: &[i32], private: &[i32]) -> bool {
    (user == owner || profiles.contains(&user)) && !private.contains(&user)
}
fn placement(ui: &mut Ui, child: &Obj, gravity: i32) -> Result {
    let lp = ui
        .env
        .call_method(
            child,
            "getLayoutParams",
            "()Landroid/view/ViewGroup$LayoutParams;",
            &[],
        )?
        .l()?;
    ui.env.set_field(&lp, "gravity", "I", gravity.into())?;
    ui.env.call_method(
        child,
        "setLayoutParams",
        "(Landroid/view/ViewGroup$LayoutParams;)V",
        &[JValue::Object(&lp)],
    )?;
    Ok(())
}

fn resize_handle(ui: &mut Ui, frame: &Obj, frame_id: i32, id: i32, initial: i32) -> Result {
    let handle = ui.view("android/widget/FrameLayout")?;
    let bar = ui.view("android/view/View")?;
    ui.background(&bar, ui.state.muted)?;
    ui.add(&handle, &bar, ui.dp(40), ui.dp(3))?;
    placement(ui, &bar, 17)?;
    ui.add(frame, &handle, MATCH, ui.dp(HANDLE))?;
    placement(ui, &handle, 80)?;
    let description = ui.s("widget_options");
    ui.describe(&handle, &description)?;
    ui.on_click(&handle, move |ui| options(ui, id))?;
    ui.on_long(&handle, move |ui| options(ui, id))?;
    let start_y = Cell::new(0f32);
    let height = Cell::new(initial);
    let dragging = Cell::new(false);
    ui.on_motion(&handle, move |ui, action| {
        let wrapper = ui.find(frame_id)?;
        if wrapper.is_null() {
            return Ok(false);
        }
        match action {
            0 => {
                start_y.set(ui.motion_raw_y()?);
                dragging.set(false);
                ui.env.call_method(
                    wrapper,
                    "requestDisallowInterceptTouchEvent",
                    "(Z)V",
                    &[true.into()],
                )?;
            }
            2 => {
                let delta = (ui.motion_raw_y()? - start_y.get()) / ui.state.density;
                if !dragging.get() && delta.abs() < 4. {
                    return Ok(true);
                }
                dragging.set(true);
                let next = (initial + delta as i32).clamp(MIN_HEIGHT, MAX_HEIGHT);
                if next != height.get() {
                    let lp = ui
                        .env
                        .call_method(
                            &wrapper,
                            "getLayoutParams",
                            "()Landroid/view/ViewGroup$LayoutParams;",
                            &[],
                        )?
                        .l()?;
                    ui.env.set_field(&lp, "height", "I", ui.dp(next).into())?;
                    ui.env.call_method(
                        &wrapper,
                        "setLayoutParams",
                        "(Landroid/view/ViewGroup$LayoutParams;)V",
                        &[JValue::Object(&lp)],
                    )?;
                    height.set(next);
                }
            }
            1 | 3 => {
                ui.env.call_method(
                    wrapper,
                    "requestDisallowInterceptTouchEvent",
                    "(Z)V",
                    &[false.into()],
                )?;
                if dragging.get() {
                    let mut store = Store::read(ui);
                    store.resize(id, height.get());
                    store.save(ui)?;
                    ui.refresh()?;
                } else if action == 1 {
                    options(ui, id)?;
                }
            }
            _ => {}
        }
        Ok(true)
    })
}

pub(super) fn options(ui: &mut Ui, id: i32) -> Result {
    let store = Store::read(ui);
    let Some(index) = store.ids.iter().position(|&saved| saved == id) else {
        return Ok(());
    };
    ui.sheet(|ui, sheet| {
        let title = ui.s("widget_options");
        sheet.title(ui, &title)?;
        home::option(ui, sheet, "swap_widget", move |ui| picker::open(ui, id))?;
        for (offset, key) in [(-1, "move_up"), (1, "move_down")] {
            if index
                .checked_add_signed(offset)
                .is_some_and(|i| i < store.ids.len())
            {
                home::option(ui, sheet, key, move |ui| {
                    let mut store = Store::read(ui);
                    store.move_by(id, offset);
                    store.save(ui)?;
                    ui.refresh()
                })?;
            }
        }
        let remove = ui.s("remove_widget");
        sheet.row(
            ui,
            crate::sheet::Row::new(&remove).destructive(),
            move |ui| {
                let mut store = Store::read(ui);
                store.forget(id);
                store.save(ui)?;
                if delete(ui, id).is_err() {
                    ui.env.exception_clear()?;
                    ui.state.widgets.swept = false;
                }
                ui.refresh()
            },
        )?;
        Ok(())
    })
}

// A cached host view also retains its parent chain. Keep the provider's
// live view and measured size, but release the old Home tree on navigation.
pub(crate) fn detach(ui: &mut Ui) {
    for cached in ui.state.widgets.views.values() {
        if let Err(error) = keep_parent(ui.env, &cached.view, &Obj::null()) {
            crate::bridge::report(ui.env, "detach widget", Some(&error));
        }
    }
}

fn keep_parent(env: &mut JNIEnv, view: &GlobalRef, expected: &Obj) -> Result<bool> {
    let parent = env
        .call_method(view, "getParent", "()Landroid/view/ViewParent;", &[])?
        .l()?;
    if parent.is_null() {
        return Ok(false);
    }
    if !expected.is_null() && env.is_same_object(&parent, expected)? {
        return Ok(true);
    }
    env.call_method(
        parent,
        "removeView",
        "(Landroid/view/View;)V",
        &[view.as_obj().into()],
    )?;
    Ok(false)
}

fn attach(
    ui: &mut Ui,
    container: &Obj,
    provider: Provider,
    id: i32,
    height: i32,
    packages: Packages,
    configuration: i32,
) -> Result<String> {
    if !allowed_profile(
        provider.profile,
        ui.state.user,
        &ui.state.profiles,
        &ui.state.private_users,
    ) {
        return Err(jni::errors::Error::NullPtr("widget profile unavailable"));
    }
    let key = ViewKey {
        component: provider.component.clone(),
        profile: provider.profile,
        packages,
        configuration,
    };
    let width = ui.state.widgets.width_dp;
    let previous = ui.state.widgets.views.remove(&id);
    let (view, dimensions, attached) = if let Some(cached) = previous
        && cached.key.reusable(
            &key,
            ui.env.get_field(&cached.view, "showedError", "Z")?.z()?,
        ) {
        let view = cached.view;
        let attached = keep_parent(ui.env, &view, container)?;
        (view, Some(cached.dimensions), attached)
    } else {
        let host = host(ui)?;
        let view = ui.env.call_method(host, "createView",
            "(Landroid/content/Context;ILandroid/appwidget/AppWidgetProviderInfo;)Landroid/appwidget/AppWidgetHostView;",
            &[JValue::Object(ui.activity),id.into(),provider.info.as_obj().into()])?.l()?;
        (ui.env.new_global_ref(view)?, None, false)
    };
    let dimensions = if size_changed(dimensions, width, height) {
        update_size(ui, &view, width, height)?;
        (width, height)
    } else {
        dimensions.unwrap_or_default()
    };
    if !attached {
        ui.clear(container)?;
        ui.add(container, &view, MATCH, MATCH)?;
        super::touch::observe(ui, container, id)?;
    }
    ui.state.widgets.views.insert(
        id,
        Cached {
            view,
            key,
            scan: ui.state.app_generation,
            dimensions,
        },
    );
    Ok(provider.component)
}

fn update_size(ui: &mut Ui, view: &Obj, width: i32, height: i32) -> Result {
    if ui.state.sdk >= 31 {
        let size = ui.env.new_object(
            "android/util/SizeF",
            "(FF)V",
            &[(width as f32).into(), (height as f32).into()],
        )?;
        let sizes = ui
            .env
            .call_static_method(
                "java/util/Collections",
                "singletonList",
                "(Ljava/lang/Object;)Ljava/util/List;",
                &[(&size).into()],
            )?
            .l()?;
        // Android 12+ writes the size list into this Bundle. The older
        // width/height overload below permits null options.
        let options = ui.env.new_object("android/os/Bundle", "()V", &[])?;
        ui.env.call_method(
            view,
            "updateAppWidgetSize",
            "(Landroid/os/Bundle;Ljava/util/List;)V",
            &[(&options).into(), (&sizes).into()],
        )?;
    } else {
        ui.env.call_method(
            view,
            "updateAppWidgetSize",
            "(Landroid/os/Bundle;IIII)V",
            &[
                JValue::Object(&JObject::null()),
                width.into(),
                height.into(),
                width.into(),
                height.into(),
            ],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_healthy_widget_survives_an_unchanged_monitored_scan() {
        let view = |profile: i32, stamp, monitored, scan, configuration| ViewKey {
            component: "example/widget".into(),
            profile,
            packages: Packages::at(stamp, monitored, scan),
            configuration,
        };
        let original = view(0, 7, true, 1, 21);
        let resumed = view(0, 7, true, 2, 21);
        assert!(original.reusable(&resumed, false));
        assert!(!original.reusable(&resumed, true));
        assert!(!original.reusable(&view(10, 7, true, 2, 21), false));
        assert!(!original.reusable(&view(0, 8, true, 2, 21), false));
        assert!(!original.reusable(&view(0, 7, true, 2, 22), false));
        let no_monitor = view(0, 7, false, 1, 21);
        assert!(!original.reusable(&no_monitor, false));
        assert!(!no_monitor.reusable(&view(0, 7, false, 2, 21), false));
    }
    #[test]
    fn profile_discovery_only_coalesces_an_owner_lookup_from_this_scan() {
        let packages = Packages::Monitored(7);
        let key = ViewKey {
            component: "example/widget".into(),
            profile: 12,
            packages,
            configuration: 21,
        };
        assert!(key.checked_for_scan(1, 1, 12, packages, 21));
        assert!(!key.checked_for_scan(1, 2, 12, packages, 21));
        assert!(!key.checked_for_scan(1, 1, 0, packages, 21));
        assert!(!key.checked_for_scan(1, 1, 12, Packages::Monitored(8), 21));
        assert!(!key.checked_for_scan(1, 1, 12, packages, 22));
        let unmonitored = ViewKey {
            packages: Packages::Unmonitored(1),
            ..key
        };
        assert!(!unmonitored.checked_for_scan(1, 1, 12, unmonitored.packages, 21));
    }

    #[test]
    fn discard_stopped_or_stale_provider_results_before_reusing_a_host_view() {
        use super::{ProviderReply::*, provider_reply};
        assert_eq!(provider_reply(false, 1, 2, false), Ignore);
        assert_eq!(provider_reply(false, 1, 1, true), Ignore);
        assert_eq!(provider_reply(true, 1, 2, true), Refresh);
        assert_eq!(provider_reply(true, 1, 1, false), Refresh);
        assert_eq!(provider_reply(true, 1, 1, true), Attach);
    }

    #[test]
    fn report_once_per_measured_widget_size_in_either_callback_order() {
        assert!(!super::size_changed(None, 0, 200));
        assert!(super::size_changed(None, 340, 200));
        let cached = Some((340, 200));
        assert!(!super::size_changed(cached, 0, 200));
        assert!(!super::size_changed(cached, 340, 200));
        assert!(super::size_changed(cached, 320, 200));
        assert!(super::size_changed(cached, 340, 220));
    }

    #[test]
    fn unavailable_or_private_profiles_never_reuse_the_personal_copy() {
        assert!(allowed_profile(0, 0, &[], &[]));
        assert!(allowed_profile(10, 0, &[0, 10], &[]));
        assert!(!allowed_profile(10, 0, &[0, 10], &[10]));
        assert!(!allowed_profile(10, 0, &[0], &[]));
        assert_eq!(profile_id("UserHandle{10}"), Some(10));
        assert_eq!(profile_id("unknown"), None);
    }
}
