//! Monitor the selected flash-equipped camera only. A Quick Settings change
//! while Home is showing must affect the next gesture's toggle direction.
use crate::{Obj, Page, Result, Ui};
use jni::objects::{GlobalRef, JObjectArray, JValue};

#[derive(Default)]
pub(super) struct State {
    camera: String,
    enabled: bool,
    listener: Option<GlobalRef>,
}

pub(crate) fn torch_changed(ui: &mut Ui, id: &str, enabled: bool) -> Result {
    let state = &mut ui.state.home.torch;
    if state.camera == id && state.listener.is_some() {
        state.enabled = enabled;
    }
    Ok(())
}

fn configured(ui: &Ui) -> bool {
    const FLASHLIGHT: i32 = 5;
    ui.int("DOUBLE_TAP_ACTION", -1) == FLASHLIGHT
        || (ui.int("SWIPE_LEFT_ACTION", -1) == FLASHLIGHT && ui.boolean("SWIPE_LEFT_ENABLED", true))
        || (ui.int("SWIPE_RIGHT_ACTION", -1) == FLASHLIGHT
            && ui.boolean("SWIPE_RIGHT_ENABLED", true))
}

fn property<'j>(ui: &mut Ui<'_, 'j>, details: &Obj, key: &str) -> Result<Obj<'j>> {
    let field = ui
        .env
        .get_static_field(
            "android/hardware/camera2/CameraCharacteristics",
            key,
            "Landroid/hardware/camera2/CameraCharacteristics$Key;",
        )?
        .l()?;
    ui.env
        .call_method(
            details,
            "get",
            "(Landroid/hardware/camera2/CameraCharacteristics$Key;)Ljava/lang/Object;",
            &[(&field).into()],
        )?
        .l()
}

fn camera(ui: &mut Ui, manager: &Obj) -> Result<String> {
    let ids = JObjectArray::from(
        ui.env
            .call_method(manager, "getCameraIdList", "()[Ljava/lang/String;", &[])?
            .l()?,
    );
    let mut fallback = String::new();
    for index in 0..ui.env.get_array_length(&ids)? {
        let id = ui.env.get_object_array_element(&ids, index)?;
        let info = ui
            .env
            .call_method(
                manager,
                "getCameraCharacteristics",
                "(Ljava/lang/String;)Landroid/hardware/camera2/CameraCharacteristics;",
                &[(&id).into()],
            )?
            .l()?;
        let flash = property(ui, &info, "FLASH_INFO_AVAILABLE")?;
        if flash.is_null() || !ui.env.call_method(flash, "booleanValue", "()Z", &[])?.z()? {
            continue;
        }
        let facing = property(ui, &info, "LENS_FACING")?;
        if !facing.is_null() && ui.env.call_method(facing, "intValue", "()I", &[])?.i()? == 1 {
            return ui.str(&id);
        }
        if fallback.is_empty() {
            fallback = ui.str(&id)?;
        }
    }
    Ok(fallback)
}

fn register(ui: &mut Ui) -> Result {
    if ui.state.home.torch.listener.is_some() {
        return Ok(());
    }
    let manager = ui.service("camera")?;
    let id = camera(ui, &manager)?;
    if id != ui.state.home.torch.camera {
        ui.state.home.torch.enabled = false;
        ui.state.home.torch.camera = id;
    }
    if ui.state.home.torch.camera.is_empty() {
        return Ok(());
    }
    let listener = ui.env.new_object(
        "com/parem/launcher/rust/Torch",
        "(Landroid/app/Activity;)V",
        &[JValue::Object(ui.activity)],
    )?;
    ui.env.call_method(
        manager,
        "registerTorchCallback",
        "(Landroid/hardware/camera2/CameraManager$TorchCallback;Landroid/os/Handler;)V",
        &[(&listener).into(), JValue::Object(&Obj::null())],
    )?;
    ui.state.home.torch.listener = Some(ui.env.new_global_ref(listener)?);
    Ok(())
}

pub(crate) fn start(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Home || !configured(ui) {
        return stop(ui);
    }
    if register(ui).is_err() {
        ui.env.exception_clear()?;
    }
    Ok(())
}

pub(crate) fn stop(ui: &mut Ui) -> Result {
    if let Some(listener) = ui.state.home.torch.listener.take() {
        let result = ui.service("camera").and_then(|manager| {
            ui.env.call_method(
                manager,
                "unregisterTorchCallback",
                "(Landroid/hardware/camera2/CameraManager$TorchCallback;)V",
                &[JValue::Object(listener.as_obj())],
            )
        });
        if result.is_err() {
            ui.env.exception_clear()?;
        }
    }
    Ok(())
}

fn apply(ui: &mut Ui) -> Result {
    register(ui)?;
    let camera = &ui.state.home.torch.camera;
    if camera.is_empty() {
        return Err(jni::errors::Error::NullPtr("no rear camera flash"));
    }
    let id = ui.js(camera)?;
    let enabled = !ui.state.home.torch.enabled;
    let manager = ui.service("camera")?;
    ui.env.call_method(
        manager,
        "setTorchMode",
        "(Ljava/lang/String;Z)V",
        &[(&id).into(), enabled.into()],
    )?;
    ui.state.home.torch.enabled = enabled;
    Ok(())
}

pub(super) fn toggle(ui: &mut Ui) -> Result {
    if apply(ui).is_err() {
        ui.env.exception_clear()?;
        super::message(ui, "home_rust_bad_torch")?;
    }
    Ok(())
}
