//! The generated Android classes have no state or decision-making beyond
//! lifecycle forwarding. These are their native implementations.
use crate::{
    Obj, Page, Result, State, Ui, apps, documents, drawer, events::Event, home_rules, services,
    widgets,
};
use jni::{
    JNIEnv,
    objects::{JIntArray, JString},
    sys::{jboolean, jobject},
};
use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
};

thread_local! {
    // singleTask normally means one entry. Keep overlapping owners distinct
    // without hashing every input event or reserving several large States.
    static ACTIVITIES: RefCell<Vec<(i32, State)>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn guard<'j, R: Default>(
    mut env: JNIEnv<'j>,
    method: &str,
    call: impl FnOnce(&mut JNIEnv<'j>) -> Result<R>,
) -> R {
    match catch_unwind(AssertUnwindSafe(|| call(&mut env))) {
        Ok(Ok(value)) => return value,
        Ok(Err(err)) => report(&mut env, method, Some(&err)),
        Err(_) => report(&mut env, method, None),
    }
    R::default()
}

/// Report only the error kind and method. Android exception messages can
/// contain search terms, document names, contact data and app labels.
pub(super) fn report(env: &mut JNIEnv, method: &str, error: Option<&jni::errors::Error>) {
    let kind = if matches!(env.exception_check(), Ok(true)) {
        let pending = env.exception_occurred();
        let _ = env.exception_clear();
        pending
            .and_then(|exception| {
                let class = env.get_object_class(exception)?;
                let name = env
                    .call_method(class, "getName", "()Ljava/lang/String;", &[])?
                    .l()?;
                apps::java_string(env, name)
            })
            .unwrap_or_else(|_| {
                let _ = env.exception_clear();
                "Android exception".to_string()
            })
    } else {
        error.map_or_else(
            || "Rust panic".into(),
            |e| format!("{:?}", std::mem::discriminant(e)),
        )
    };
    if let (Ok(tag), Ok(message)) = (
        env.new_string("ParemRust"),
        env.new_string(format!("{method} failed ({kind})")),
    ) {
        let _ = env.call_static_method(
            "android/util/Log",
            "e",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[(&tag).into(), (&message).into()],
        );
    }
    if matches!(env.exception_check(), Ok(true)) {
        let _ = env.exception_clear();
    }
}

pub(super) fn to_string(env: &mut JNIEnv, value: &Obj) -> Result<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    let s = env
        .call_method(value, "toString", "()Ljava/lang/String;", &[])?
        .l()?;
    let s = env.auto_local(JString::from(s));
    Ok(env.get_string(&s)?.into())
}

fn with_owner<'j, R: Default>(
    env: &mut JNIEnv<'j>,
    owner: &Obj<'j>,
    method: &str,
    action: impl FnOnce(&mut Ui<'_, 'j>) -> Result<R>,
) -> Result<R> {
    let id = if method == "create" {
        use std::sync::atomic::{AtomicI32, Ordering};
        static NEXT: AtomicI32 = AtomicI32::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        env.set_field(owner, "nativeHandle", "I", id.into())?;
        id
    } else {
        env.get_field(owner, "nativeHandle", "I")?.i()?
    };
    with_state(id, method, |state| {
        action(&mut Ui {
            env,
            activity: owner,
            motion: Obj::null(),
            motion_view: Obj::null(),
            state,
        })
    })
}

fn with_state<R: Default>(
    id: i32,
    method: &str,
    action: impl FnOnce(&mut State) -> Result<R>,
) -> Result<R> {
    ACTIVITIES.with(|activities| {
        // Android can synchronously call TextWatcher during setText or dismiss
        // a dialog during a screen switch. The caller owns those state changes.
        let Ok(mut owners) = activities.try_borrow_mut() else {
            return Ok(R::default());
        };
        if method == "create" {
            owners.push((id, State::default()));
        }
        let Some(index) = owners.iter().position(|(handle, _)| *handle == id) else {
            return Ok(R::default());
        };
        if method == "destroy" {
            // Remove first so even a failed cleanup releases the state.
            let (_, mut state) = owners.swap_remove(index);
            return action(&mut state);
        }
        action(&mut owners[index].1)
    })
}

macro_rules! activity{
    ($method:ident($ui:ident $(,$arg:ident:$ty:ty)*) -> $ret:ty $body:block) => {
        #[allow(non_snake_case)]
        #[unsafe(export_name=concat!("Java_com_parem_launcher_MainActivity_",stringify!($method)))]
        pub extern "system" fn $method<'j>(env:JNIEnv<'j>,owner:Obj<'j>,$($arg:$ty),*)->$ret{
            guard(env,stringify!($method),|env|with_owner(env,&owner,stringify!($method),|$ui|$body))
        }
    }
}
activity!(create(ui,state:Obj<'j>)->(){ui.create(&state)});
activity!(save(ui,state:Obj<'j>)->(){crate::saved::save(ui,&state)});
activity!(start(ui)->(){ui.state.started=true; ui.start_calm()?; crate::home::start(ui)?; widgets::start(ui)});
activity!(resume(ui)->(){ui.resume()});
activity!(windowFocus(ui,focused:jboolean)->(){
    if focused != 0 { ui.window_focused()?; }
    Ok(())
});
activity!(pause(ui)->(){ui.pause()});
activity!(stop(ui)->(){ui.state.started=false; ui.stop_calm()?; crate::home::stop(ui)?; services::stop(ui)?; widgets::stop(ui)});
activity!(destroy(ui)->(){
    crate::home::release_clock(ui);
    // Failure in one Android service must not prevent the others releasing
    // references to this Activity.
    if let Err(e) = ui.unmonitor_apps() { report(ui.env, "unregister apps", Some(&e)); }
    if let Err(e) = ui.dismiss_all() { report(ui.env, "dismiss dialogs", Some(&e)); }
    if let Err(e) = widgets::destroy(ui) { report(ui.env, "release widgets", Some(&e)); }
    ui.cancel_callbacks()
});
activity!(configurationChanged(ui,_config:Obj<'j>)->(){ui.configuration_changed()});
activity!(newIntent(ui,_intent:Obj<'j>)->(){ui.new_intent()});
activity!(onBackPressed(ui)->(){ui.back()});
activity!(activityResult(ui,request:i32,result:i32,data:Obj<'j>)->(){
    if request == 101 {return ui.home_result(result);}
    if !drawer::activity_result(ui,request,result)? && !widgets::activity_result(ui,request,result,&data)? && !services::service_result(ui,request,result,&data)? {
        documents::activity_result(ui,request,result,&data)?;
    }
    Ok(())
});
activity!(permissionResult(ui,request:i32,_names:Obj<'j>,results:JIntArray<'j>)->(){
    let mut value=[-1];
    if !results.is_null() && ui.env.get_array_length(&results)?>0{
        ui.env.get_int_array_region(&results,0,&mut value)?;
    }
    #[cfg(feature = "full")]
    if crate::pairing::permission(ui,request,value[0]==0)? {return Ok(());}
    drawer::permission_result(ui,request,value[0]==0)?;
    Ok(())
});
activity!(keyDown(ui,key:i32,event:Obj<'j>)->jboolean{
    if !ui.state.dialogs.is_empty(){return Ok(0);}
    if !matches!(ui.state.page,Page::Home|Page::Drawer){return Ok(0);}
    let meta=ui.env.call_method(&event,"getMetaState","()I",&[])?.i()?;
    let shortcut=meta & (0x1000|0x2|0x10000)!=0; // Ctrl, Alt or Meta
    if ui.state.page==Page::Drawer {
        return Ok((!shortcut && drawer::opening_key(ui,key,&event)?).into());
    }
    // Holding a key across a return to Home must not reopen the drawer.
    if ui.env.call_method(&event,"getRepeatCount","()I",&[])?.i()?!=0 {return Ok(0);}
    let ch=ui.env.call_method(&event,"getUnicodeChar","()I",&[])?.i()? as u32;
    let ch=char::from_u32(ch).unwrap_or_default();
    match home_rules::home_key(key==82,ch.is_alphanumeric(),shortcut){
        1=>crate::home::open_drawer(ui,None)?,
        2=>crate::home::open_drawer(ui,Some(ch))?,
        _=>return Ok(0),
    }
    Ok(1)
});

fn target<'j>(env: &mut JNIEnv<'j>, listener: &Obj) -> Result<(Obj<'j>, i32)> {
    let owner = env
        .get_field(listener, "owner", "Landroid/app/Activity;")?
        .l()?;
    let token = env.get_field(listener, "token", "I")?.i()?;
    Ok((owner, token))
}

macro_rules! listener{
    ($method:ident($ui:ident,$token:ident $(,$arg:ident:$ty:ty)*) -> $ret:ty $body:block) => {
        #[allow(non_snake_case)]
        #[unsafe(export_name=concat!("Java_com_parem_launcher_rust_Listener_",stringify!($method)))]
        pub extern "system" fn $method<'j>(env:JNIEnv<'j>,receiver:Obj<'j>,$($arg:$ty),*)->$ret{
            guard(env,stringify!($method),|env|{
                let (owner,$token)=target(env,&receiver)?;
                with_owner(env,&owner,stringify!($method),|$ui|$body)
            })
        }
    }
}
listener!(onClick(ui,t,_view:Obj<'j>)->(){ui.run_event(t,Event::Action,false)?;Ok(())});
listener!(onLongClick(ui,t,_view:Obj<'j>)->jboolean{Ok(ui.run_event(t,Event::Action,false)?.into())});
listener!(onTouch(ui,t,view:Obj<'j>,motion:Obj<'j>)->jboolean{
    ui.motion=motion;
    ui.motion_view=view;
    Ok(ui.run_event(t,Event::Motion,false)?.into())
});
listener!(onItemClick(ui,t,_list:Obj<'j>,_child:Obj<'j>,pos:i32,_id:i64)->(){
    ui.run_event(t,Event::Item(pos),false)?;Ok(())
});
listener!(onItemLongClick(ui,t,_list:Obj<'j>,_child:Obj<'j>,pos:i32,_id:i64)->jboolean{
    Ok(ui.run_event(t,Event::Item(pos),false)?.into())
});
listener!(afterTextChanged(ui,t,editable:Obj<'j>)->(){
    let text=ui.str(&editable)?;
    ui.run_event(t,Event::Text(text),false)?;Ok(())
});
listener!(onEditorAction(ui,t,_text:Obj<'j>,_id:i32,key:Obj<'j>)->jboolean{
    if !key.is_null() && ui.env.call_method(&key,"getAction","()I",&[])?.i()?!=0 {return Ok(1);}
    Ok(ui.run_event(t,Event::Action,false)?.into())
});
listener!(run(ui,t)->(){ui.run_event(t,Event::Action,true)?;Ok(())});
listener!(onDismiss(ui,_t,dialog:Obj<'j>)->(){
    if let Some(current)=ui.state.dialogs.last() && ui.env.is_same_object(current.as_obj(),&dialog)?{
        ui.dismissed()?;
    }
    Ok(())
});

#[unsafe(export_name = "Java_com_parem_launcher_rust_Listener_onApplyWindowInsets")]
pub extern "system" fn insets<'j>(
    env: JNIEnv<'j>,
    _listener: Obj<'j>,
    view: Obj<'j>,
    insets: Obj<'j>,
) -> jobject {
    // Insets can arrive synchronously during setContentView.
    guard(env, "insets", |env| crate::ui::insets(env, &view, &insets));
    insets.into_raw()
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_Adapter_getView")]
pub extern "system" fn get_view<'j>(
    env: JNIEnv<'j>,
    adapter: Obj<'j>,
    position: i32,
    reused: Obj<'j>,
    _parent: Obj<'j>,
) -> jobject {
    guard(env, "getView", |env| {
        let (owner, token) = target(env, &adapter)?;
        let result = with_owner(env, &owner, "getView", |ui| {
            Ok(ui.bind_view(token, position, reused)?.into_raw())
        });
        match result {
            Ok(raw) if !raw.is_null() => Ok(raw),
            fallback => {
                if let Err(e) = fallback {
                    report(env, "bind row", Some(&e));
                }
                Ok(env
                    .new_object(
                        "android/widget/TextView",
                        "(Landroid/content/Context;)V",
                        &[(&owner).into()],
                    )?
                    .into_raw())
            }
        }
    })
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_ClockFormat_onChange")]
pub extern "system" fn clock_format<'j>(
    env: JNIEnv<'j>,
    observer: Obj<'j>,
    _self_change: jboolean,
) {
    guard(env, "clock.formatChanged", |env| {
        let owner = env
            .get_field(&observer, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, "clock.formatChanged", |ui| {
            crate::home::format_changed(ui, &observer)
        })
    })
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_ProfileChanges_onReceive")]
pub extern "system" fn profiles_changed<'j>(
    env: JNIEnv<'j>,
    receiver: Obj<'j>,
    _context: Obj<'j>,
    _intent: Obj<'j>,
) {
    guard(env, "profiles changed", |env| {
        let owner = env
            .get_field(&receiver, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, "profiles changed", |ui| {
            ui.invalidate_profiles()
        })
    })
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_ClockUpdates_onReceive")]
pub extern "system" fn clock_changed<'j>(
    env: JNIEnv<'j>,
    receiver: Obj<'j>,
    _ctx: Obj<'j>,
    intent: Obj<'j>,
) {
    guard(env, "clock.changed", |env| {
        let owner = env
            .get_field(&receiver, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, "clock.changed", |ui| {
            crate::home::clock_changed(ui, &receiver, &intent)
        })
    })
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_WidgetHost_providers")]
pub extern "system" fn providers<'j>(env: JNIEnv<'j>, host: Obj<'j>) {
    guard(env, "widget providers", |env| {
        let owner = env
            .get_field(&host, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, "widget providers", widgets::providers_changed)
    })
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_AppChanges_onShortcutsChanged")]
pub extern "system" fn shortcuts<'j>(
    env: JNIEnv<'j>,
    callback: Obj<'j>,
    _package: Obj<'j>,
    _items: Obj<'j>,
    _user: Obj<'j>,
) {
    guard(env, "shortcuts changed", |env| {
        let owner = env
            .get_field(&callback, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, "shortcuts changed", drawer::shortcuts_changed)
    })
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_AppChanges_invalidate")]
pub extern "system" fn invalidate<'j>(env: JNIEnv<'j>, callback: Obj<'j>) {
    guard(env, "packages changed", |env| {
        let owner = env
            .get_field(&callback, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, "packages changed", |ui| ui.invalidate_apps())
    })
}

#[unsafe(export_name = "Java_com_parem_launcher_ParemBackupAgent_onRestoreFinished")]
pub extern "system" fn restored<'j>(env: JNIEnv<'j>, agent: Obj<'j>) {
    guard(env, "restore", |env| crate::prefs::restored(env, &agent));
}

#[unsafe(export_name = "Java_com_parem_launcher_ParemApp_create")]
pub extern "system" fn app_create<'j>(env: JNIEnv<'j>, application: Obj<'j>) {
    guard(env, "application", |env| {
        crate::crash::install(env, &application)
    });
}
fn torch<'j>(env: JNIEnv<'j>, callback: Obj<'j>, camera: Obj<'j>, enabled: bool) {
    guard(env, "torch", |env| {
        let owner = env
            .get_field(&callback, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, "torch", |ui| {
            let id = apps::java_string(ui.env, camera)?;
            crate::home::torch_changed(ui, &id, enabled)
        })
    })
}
#[unsafe(export_name = "Java_com_parem_launcher_rust_Torch_onTorchModeChanged")]
pub extern "system" fn torch_changed<'j>(
    env: JNIEnv<'j>,
    callback: Obj<'j>,
    camera: Obj<'j>,
    enabled: jboolean,
) {
    torch(env, callback, camera, enabled != 0)
}
#[unsafe(export_name = "Java_com_parem_launcher_rust_Torch_onTorchModeUnavailable")]
pub extern "system" fn torch_unavailable<'j>(env: JNIEnv<'j>, callback: Obj<'j>, camera: Obj<'j>) {
    torch(env, callback, camera, false)
}

fn accessibility<'j, R: Default>(
    env: JNIEnv<'j>,
    receiver: Obj<'j>,
    name: &str,
    call: impl FnOnce(&mut Ui<'_, 'j>) -> Result<R>,
) -> R {
    guard(env, name, |env| {
        let owner = env
            .get_field(&receiver, "owner", "Landroid/app/Activity;")?
            .l()?;
        with_owner(env, &owner, name, call)
    })
}
#[unsafe(export_name = "Java_com_parem_launcher_rust_HomeActions_initInfo")]
pub extern "system" fn home_info<'j>(env: JNIEnv<'j>, receiver: Obj<'j>, info: Obj<'j>) {
    accessibility(env, receiver, "home accessibility", |ui| {
        crate::home::accessibility_info(ui, &info)
    })
}
#[unsafe(export_name = "Java_com_parem_launcher_rust_HomeActions_action")]
pub extern "system" fn home_action<'j>(
    env: JNIEnv<'j>,
    receiver: Obj<'j>,
    action: i32,
) -> jboolean {
    accessibility(env, receiver, "home action", |ui| {
        Ok(crate::home::accessibility_action(ui, action)?.into())
    })
}
#[unsafe(export_name = "Java_com_parem_launcher_rust_HomeActions_onTouchExplorationStateChanged")]
pub extern "system" fn exploration<'j>(env: JNIEnv<'j>, receiver: Obj<'j>, enabled: jboolean) {
    accessibility(env, receiver, "touch exploration", |ui| {
        crate::home::exploration_changed(ui, enabled != 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callbacks_only_reach_their_live_owner_outside_nested_dispatch() -> Result {
        with_state(1, "create", |state| {
            state.visit = 4;
            let nested = with_state(1, "afterTextChanged", |_| Ok(true))?;
            assert!(!nested);
            Ok(())
        })?;
        with_state(2, "create", |state| {
            state.visit = 9;
            Ok(())
        })?;
        assert_eq!(with_state(1, "destroy", |state| Ok(state.visit))?, 4);
        assert!(!with_state(1, "run", |_| Ok(true))?);
        assert_eq!(with_state(2, "run", |state| Ok(state.visit))?, 9);
        let failed: Result = with_state(2, "destroy", |_| Err(jni::errors::Error::JavaException));
        assert!(failed.is_err());
        assert!(!with_state(2, "run", |_| Ok(true))?);
        Ok(())
    }
}
