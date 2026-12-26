//! Android AppWidgetHost lifecycle, binding, configuration and saved-ID reconciliation.
//! The host belongs to the activity so provider updates continue across screen changes.
mod edit;
mod page;
mod picker;
mod store;
mod touch;
mod views;

use crate::{Obj, Page, Result, Ui, home, home_rules};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JIntArray, JObject, JString, JValue},
};
use std::{cell::Cell, collections::HashMap, time::Instant};
use store::{ADD, BIND, CONFIGURE, Pending, RESULT, Store};

const HOST_ID: i32 = 1024;
const REQUEST_BIND: i32 = 3101;
const REQUEST_CONFIGURE: i32 = 3102;

// Android registers a single callback for our package and HOST_ID. Launching
// from the icon and then pressing Home can start a second Activity before
// the first stops. Only the most recent registration may stop listening.
// Activities and all widget host calls run on Android's main thread.
thread_local! {
    static HOST_GENERATION: Cell<u64> = const { Cell::new(0) };
}

#[derive(Default)]
struct Registration(Option<u64>);

impl Registration {
    fn current(&self) -> bool {
        self.0 == Some(HOST_GENERATION.get())
    }

    fn acquired(&mut self) {
        let next = HOST_GENERATION.get().wrapping_add(1);
        HOST_GENERATION.set(next);
        self.0 = Some(next);
    }

    fn release(&mut self) -> bool {
        self.0.take() == Some(HOST_GENERATION.get())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    Home,
    Space,
}

impl Surface {
    pub(crate) fn for_page(page: Page) -> Option<Self> {
        match page {
            Page::Home => Some(Self::Home),
            Page::Widgets => Some(Self::Space),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) restore_scroll: Option<i32>,
    host: Option<GlobalRef>,
    manager: Option<GlobalRef>,
    registration: Registration,
    swept: bool,
    loading: bool,
    width_dp: i32,
    views: HashMap<i32, views::Cached>,
    picker_generation: u64,
    provider_generation: u64,
    swipe: page::Swipe,
    editing: bool,
    /// Undoes the resize under the finger.
    resizing: Option<crate::Dismiss>,
    /// When a widget's own setup screen was asked for.
    setup: Option<Instant>,
}

pub(crate) fn pick(ui: &mut Ui) -> Result {
    picker::open(ui, ADD)
}

pub(crate) fn height_px(ui: &Ui) -> i32 {
    let store = Store::read(ui);
    store
        .visible(Surface::Home)
        .into_iter()
        .map(|id| ui.dp(store.height(id)))
        .sum()
}

pub(crate) use edit::stop_editing;
pub(crate) use page::{render_page, scroll_position};
pub(crate) use views::{detach, drop_event, measure_width, render};

/// Profile enumeration and provider lookup are independent. If the
/// provider arrived first, retry any work widget with the resolved users.
pub(crate) fn profiles_ready(ui: &mut Ui) -> Result {
    if ui.state.started && Surface::for_page(ui.state.page).is_some() {
        ui.screen(views::profiles_ready)?;
    }
    Ok(())
}

/// Android may change a provider without sending a package callback.
pub(crate) fn providers_changed(ui: &mut Ui) -> Result {
    let state = &mut ui.state.widgets;
    state.provider_generation = state.provider_generation.wrapping_add(1);
    state.views.clear();
    profiles_ready(ui)
}

fn host(ui: &mut Ui) -> Result<GlobalRef> {
    if let Some(host) = &ui.state.widgets.host {
        return Ok(host.clone());
    }
    let raw = ui.env.new_object(
        "com/parem/launcher/rust/WidgetHost",
        "(Landroid/app/Activity;I)V",
        &[JValue::Object(ui.activity), JValue::Int(HOST_ID)],
    )?;
    let host = ui.env.new_global_ref(raw)?;
    ui.state.widgets.host = Some(host.clone());
    Ok(host)
}

fn manager(ui: &mut Ui) -> Result<GlobalRef> {
    if let Some(manager) = &ui.state.widgets.manager {
        return Ok(manager.clone());
    }
    let raw = ui
        .env
        .call_static_method(
            "android/appwidget/AppWidgetManager",
            "getInstance",
            "(Landroid/content/Context;)Landroid/appwidget/AppWidgetManager;",
            &[JValue::Object(ui.activity)],
        )?
        .l()?;
    if raw.is_null() {
        return Err(jni::errors::Error::NullPtr("AppWidgetManager"));
    }
    let manager = ui.env.new_global_ref(raw)?;
    ui.state.widgets.manager = Some(manager.clone());
    Ok(manager)
}

fn info<'j>(ui: &mut Ui<'_, 'j>, id: i32) -> Result<Obj<'j>> {
    let manager = manager(ui)?;
    ui.env
        .call_method(
            &manager,
            "getAppWidgetInfo",
            "(I)Landroid/appwidget/AppWidgetProviderInfo;",
            &[JValue::Int(id)],
        )?
        .l()
}

fn provider_name(env: &mut JNIEnv, info: &Obj) -> Result<String> {
    let provider = env
        .get_field(info, "provider", "Landroid/content/ComponentName;")?
        .l()?;
    let name = JString::from(
        env.call_method(provider, "flattenToString", "()Ljava/lang/String;", &[])?
            .l()?,
    );
    Ok(env.get_string(&name)?.into())
}

fn profile<'j>(env: &mut JNIEnv<'j>, info: &Obj) -> Result<Obj<'j>> {
    env.call_method(info, "getProfile", "()Landroid/os/UserHandle;", &[])?
        .l()
}

fn needs_host(ids: &[i32], pending: Option<Pending>) -> bool {
    !ids.is_empty() || pending.is_some()
}

fn delete(ui: &mut Ui, id: i32) -> Result {
    let store = Store::read(ui);
    if id <= 0 || store.ids.contains(&id) {
        return Ok(());
    }
    ui.state.widgets.views.remove(&id);
    if !needs_host(&store.ids, Pending::read(ui)) {
        stop(ui)?;
    }
    let host = host(ui)?;
    ui.env
        .call_method(host, "deleteAppWidgetId", "(I)V", &[JValue::Int(id)])?;
    Ok(())
}

fn sweep(ui: &mut Ui) -> Result {
    let host = host(ui)?;
    let array = JIntArray::from(
        ui.env
            .call_method(host, "getAppWidgetIds", "()[I", &[])?
            .l()?,
    );
    let mut ids = vec![0; ui.env.get_array_length(&array)? as usize];
    ui.env.get_int_array_region(array, 0, &mut ids)?;
    let saved = Store::read(ui);
    home_rules::orphan_ids(&mut ids, &saved.ids, Pending::read(ui).map(|p| p.id));
    for id in ids {
        delete(ui, id)?;
    }
    ui.state.widgets.swept = true;
    Ok(())
}

/// Run on the main thread with the current saved IDs and pending operation,
/// even if a bind or a swap began before the first Home layout completed.
pub(crate) fn sweep_once(ui: &mut Ui) -> Result {
    if ui.state.started && !ui.state.widgets.swept && sweep(ui).is_err() {
        // A later onStart can retry after a transient host failure.
        ui.env.exception_clear()?;
    }
    Ok(())
}

fn listen(ui: &mut Ui) -> Result {
    if !ui.state.widgets.registration.current() {
        let host = host(ui)?;
        ui.env
            .call_method(host, "startListening", "()V", &[])?
            .v()?;
        ui.state.widgets.registration.acquired();
    }
    Ok(())
}

pub(crate) fn resume(ui: &mut Ui) -> Result {
    // An overlapping Activity may also return without another onStart.
    if ui.state.widgets.registration.0.is_some() && listen(ui).is_err() {
        ui.env.exception_clear()?;
    }
    Ok(())
}

pub(crate) fn start(ui: &mut Ui) -> Result {
    // Separate preference updates can be interrupted between storing the new
    // slot and clearing the operation. Forget a completed operation, never its
    // saved allocation. Also discard orphan results so the next add can start.
    if ui.has(store::PENDING) || ui.has(RESULT) {
        match Pending::read(ui) {
            Some(op) if !op.live(&Store::read(ui).ids) => {
                Pending::clear(ui)?;
                ui.state.widgets.swept = false;
            }
            None => Pending::clear(ui)?,
            _ => {}
        }
    }
    let pending = Pending::read(ui);
    let active = needs_host(&Store::read(ui).ids, pending);
    // On a cold start with no widgets, leave host construction and the
    // orphan query to Home's existing post-layout callback. On restart
    // the same screen may already be laid out, so retry here as needed.
    if active || ui.state.initialized {
        sweep_once(ui)?;
    }
    if !active {
        return stop(ui);
    }
    if listen(ui).is_err() {
        // Some profiles disallow widget hosting. Home must still launch.
        ui.env.exception_clear()?;
    }
    views::refresh(ui)?;
    if let Some(op) = pending
        && ui.has(RESULT)
    {
        settle(ui, op, ui.boolean(RESULT, false))?;
    }
    Ok(())
}

pub(crate) fn stop(ui: &mut Ui) -> Result {
    if let Err(error) = stop_editing(ui) {
        crate::bridge::report(ui.env, "stop widget editing", Some(&error));
    }
    // A setup screen that covered Parem did open.
    ui.state.widgets.setup = None;
    if ui.state.widgets.registration.release()
        && let Some(host) = &ui.state.widgets.host
        && ui
            .env
            .call_method(host, "stopListening", "()V", &[])
            .is_err()
    {
        ui.env.exception_clear()?;
    }
    Ok(())
}

pub(crate) fn destroy(ui: &mut Ui) -> Result {
    stop(ui)?;
    // deleteHost would erase every allocation on rotation.
    ui.state.widgets = State::default();
    Ok(())
}

fn abandon(ui: &mut Ui, id: i32) -> Result {
    Pending::clear(ui)?;
    if delete(ui, id).is_err() {
        ui.env.exception_clear()?;
        ui.state.widgets.swept = false;
    }
    Ok(())
}

fn bind(ui: &mut Ui, provider: &Obj, replace: i32) -> Result {
    if !home_rules::widget_start(Pending::read(ui).is_some(), ui.has(RESULT)) {
        return home::message(ui, "widget_setup_in_progress");
    }
    let Some(surface) = Surface::for_page(ui.state.page) else {
        return Ok(());
    };
    let store = Store::read(ui);
    if replace == ADD {
        if !home_rules::widget_fits(store.ids.len() as i32, None, 0) {
            return home::message(ui, "max_widgets_reached");
        }
        let first = store.visible(Surface::Home).is_empty();
        let needed = ui.dp(store::DEFAULT_HEIGHT + if first { 8 } else { 0 });
        if !home_rules::widget_fits(store.ids.len() as i32, home::widget_room(ui), needed) {
            return home::message(ui, "widget_doesnt_fit");
        }
    } else if !store.ids.contains(&replace) {
        return Ok(());
    }
    let id = match listen(ui).and_then(|_| host(ui)).and_then(|host| {
        ui.env
            .call_method(host, "allocateAppWidgetId", "()I", &[])?
            .i()
    }) {
        Ok(id) if id > 0 => id,
        _ => {
            ui.env.exception_clear()?;
            if store.ids.is_empty() {
                stop(ui)?;
            }
            return home::message(ui, "widget_add_failed");
        }
    };
    let op = Pending {
        stage: BIND,
        id,
        replace,
        surface,
    };
    if request_bind(ui, provider, op).is_err() {
        ui.env.exception_clear()?;
        abandon(ui, id)?;
        home::message(ui, "widget_add_failed")?;
    }
    Ok(())
}

fn request_bind(ui: &mut Ui, provider: &Obj, op: Pending) -> Result {
    let manager = manager(ui)?;
    let component = ui
        .env
        .get_field(provider, "provider", "Landroid/content/ComponentName;")?
        .l()?;
    let user = profile(ui.env, provider)?;
    op.save(ui)?;
    let bound = ui
        .env
        .call_method(
            manager,
            "bindAppWidgetIdIfAllowed",
            "(ILandroid/os/UserHandle;Landroid/content/ComponentName;Landroid/os/Bundle;)Z",
            &[
                JValue::Int(op.id),
                JValue::Object(&user),
                JValue::Object(&component),
                JValue::Object(&JObject::null()),
            ],
        )?
        .z()?;
    if bound {
        return configure(ui, op, provider);
    }
    let intent = ui.intent("android.appwidget.action.APPWIDGET_BIND")?;
    let key = ui.js("appWidgetId")?;
    ui.env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;I)Landroid/content/Intent;",
        &[JValue::Object(&key), JValue::Int(op.id)],
    )?;
    for (name, value) in [
        ("appWidgetProvider", &component),
        ("appWidgetProviderProfile", &user),
    ] {
        let key = ui.js(name)?;
        ui.env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;",
            &[JValue::Object(&key), JValue::Object(value)],
        )?;
    }
    ui.start_for_result(&intent, REQUEST_BIND)
}

fn configure(ui: &mut Ui, op: Pending, provider: &Obj) -> Result {
    if op.replace != ADD && !Store::read(ui).ids.contains(&op.replace) {
        return abandon(ui, op.id);
    }
    let component = ui
        .env
        .get_field(provider, "configure", "Landroid/content/ComponentName;")?
        .l()?;
    if component.is_null() {
        return finish(ui, op, provider);
    }
    Pending {
        stage: CONFIGURE,
        ..op
    }
    .save(ui)?;
    // The host can configure a provider in another profile without exporting
    // a cross-profile intent or guessing which user owns its package.
    let options = ui.pending_start_options()?;
    let host = host(ui)?;
    ui.env.call_method(
        host,
        "startAppWidgetConfigureActivityForResult",
        "(Landroid/app/Activity;IIILandroid/os/Bundle;)V",
        &[
            JValue::Object(ui.activity),
            JValue::Int(op.id),
            JValue::Int(0),
            JValue::Int(REQUEST_CONFIGURE),
            JValue::Object(&options),
        ],
    )?;
    ui.state.widgets.setup = Some(Instant::now());
    Ok(())
}

fn finish(ui: &mut Ui, op: Pending, provider: &Obj) -> Result {
    let mut store = Store::read(ui);
    if !store.install(op, provider_name(ui.env, provider)?) {
        return abandon(ui, op.id);
    }
    store.save(ui)?;
    Pending::clear(ui)?;
    if op.replace != ADD && delete(ui, op.replace).is_err() {
        ui.env.exception_clear()?;
        ui.state.widgets.swept = false;
    }
    let target = match store.surface(op.id) {
        Surface::Home => Page::Home,
        Surface::Space => {
            if op.replace == ADD {
                // ScrollView clamps to the bottom after the new widget is laid out.
                ui.state.widgets.restore_scroll = Some(i32::MAX);
            }
            Page::Widgets
        }
    };
    if target == ui.state.page {
        ui.refresh()
    } else {
        ui.go(target)
    }
}

fn complete(ui: &mut Ui, op: Pending, success: bool) -> Result {
    let waited = ui.state.widgets.setup.take().map(|asked| asked.elapsed());
    if home_rules::widget_result(op.stage, success, None) == 1 {
        abandon(ui, op.id)?;
        if home_rules::setup_never_opened(waited) {
            return home::message(ui, "widget_add_failed");
        }
        return Ok(());
    }
    let provider = match info(ui, op.id) {
        Ok(info) => info,
        Err(_) => {
            // A failed lookup is not evidence that the binding disappeared.
            ui.env.exception_clear()?;
            ui.set_boolean(RESULT, success)?;
            return Ok(());
        }
    };
    match home_rules::widget_result(op.stage, success, Some(!provider.is_null())) {
        2 => {
            abandon(ui, op.id)?;
            home::message(ui, "widget_bind_permission_denied")
        }
        3 => configure(ui, op, &provider),
        4 => finish(ui, op, &provider),
        _ => abandon(ui, op.id),
    }
}

fn settle(ui: &mut Ui, op: Pending, success: bool) -> Result {
    if !op.live(&Store::read(ui).ids) {
        return abandon(ui, op.id);
    }
    if complete(ui, op, success).is_err() {
        ui.env.exception_clear()?;
        abandon(ui, op.id)?;
        home::message(ui, "widget_add_failed")?;
    }
    Ok(())
}

pub(crate) fn activity_result(ui: &mut Ui, request: i32, result: i32) -> Result<bool> {
    let stage = match request {
        REQUEST_BIND => BIND,
        REQUEST_CONFIGURE => CONFIGURE,
        _ => return Ok(false),
    };
    let Some(op) = Pending::read(ui) else {
        return Ok(true);
    };
    if op.stage != stage {
        return Ok(true);
    }
    // The pending id, not the result's extra, owns the allocation: a provider
    // that echoes a wrong id must not strand the add.
    settle(ui, op, result == -1)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_the_icon_activity_keeps_the_home_widget_callback() {
        let mut icon = Registration::default();
        let mut home = Registration::default();
        assert!(!icon.current());
        icon.acquired();
        assert!(icon.current());
        home.acquired();
        assert!(!icon.current());
        assert!(!icon.release());
        assert!(home.current());
        assert!(home.release());
        assert!(!home.release());
        assert!(!home.current());
    }

    #[test]
    fn an_overlapped_activity_can_reclaim_the_callback_on_resume() {
        let mut first = Registration::default();
        let mut next = Registration::default();
        first.acquired();
        next.acquired();
        assert!(next.release());
        assert!(!first.current());
        first.acquired();
        assert!(first.current());
        assert!(first.release());
    }

    #[test]
    fn listen_for_existing_widgets_or_an_unfinished_first_setup() {
        assert!(!needs_host(&[], None));
        assert!(needs_host(&[4], None));
        for stage in [BIND, CONFIGURE] {
            let op = Pending {
                stage,
                id: 8,
                replace: ADD,
                surface: Surface::Home,
            };
            assert!(needs_host(&[], Some(op)));
            assert!(needs_host(&[4], Some(op)));
        }
    }
}
