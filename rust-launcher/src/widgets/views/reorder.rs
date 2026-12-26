//! Native drag shadows and local state keep widget content inside this window.
//! Only a drop on another frame on this same page changes the saved order.
use super::{FRAME, Store, Surface};
use crate::{Obj, Page, Result, Ui};

pub(super) fn target(ui: &mut Ui, frame: &Obj, index: usize) -> Result {
    let listener = ui.listener(index as i32)?;
    ui.env
        .call_method(
            frame,
            "setOnDragListener",
            "(Landroid/view/View$OnDragListener;)V",
            &[(&listener).into()],
        )?
        .v()
}

pub(super) fn start(ui: &mut Ui, index: usize) -> Result<bool> {
    let frame = ui.find(FRAME + index as i32)?;
    if frame.is_null() || !ui.state.resumed || !ui.state.dialogs.is_empty() || ui.still()? {
        return Ok(false);
    }
    let shadow = ui.env.new_object(
        "android/view/View$DragShadowBuilder",
        "(Landroid/view/View;)V",
        &[(&frame).into()],
    )?;
    let started = ui
        .env
        .call_method(
            &frame,
            "startDragAndDrop",
            "(Landroid/content/ClipData;Landroid/view/View$DragShadowBuilder;Ljava/lang/Object;I)Z",
            &[
                (&Obj::null()).into(),
                (&shadow).into(),
                (&frame).into(),
                0.into(),
            ],
        )?
        .z()?;
    if started {
        ui.env
            .call_method(&frame, "performHapticFeedback", "(I)Z", &[0.into()])?;
    }
    Ok(started)
}

pub(crate) fn drop_event(ui: &mut Ui, index: i32, view: &Obj, event: &Obj) -> Result<bool> {
    const STARTED: i32 = 1;
    const LOCATION: i32 = 2;
    const DROP: i32 = 3;
    const ENDED: i32 = 4;
    const ENTERED: i32 = 5;
    const EXITED: i32 = 6;
    if ui.state.page != Page::Widgets || !ui.state.dialogs.is_empty() {
        return Ok(false);
    }
    let action = ui.env.call_method(event, "getAction", "()I", &[])?.i()?;
    if action == LOCATION {
        return Ok(true);
    }
    if matches!(action, EXITED | ENDED) {
        ui.background(view, 0)?;
        return Ok(true);
    }
    // Android keeps the drag going when edit mode ends under it.
    if !ui.state.widgets.editing {
        return Ok(false);
    }
    let local = ui
        .env
        .call_method(event, "getLocalState", "()Ljava/lang/Object;", &[])?
        .l()?;
    if local.is_null() || !ui.env.is_instance_of(&local, "android/view/View")? {
        return Ok(false);
    }
    let source = ui.env.call_method(&local, "getId", "()I", &[])?.i()?;
    let current = ui.find(source)?;
    let target = ui.find(FRAME + index)?;
    if !ui.env.is_same_object(&local, &current)? || !ui.env.is_same_object(view, &target)? {
        return Ok(false);
    }
    let from = source - FRAME;
    match action {
        STARTED => return Ok(true),
        ENTERED if index != from => {
            ui.background(view, (ui.state.accent & 0x00ffffff) | 0x33000000)?
        }
        DROP if index != from => {
            let mut store = Store::read(ui);
            let visible = store.visible(Surface::Space);
            let Some(&id) = visible.get(from as usize) else {
                return Ok(false);
            };
            if index as usize >= visible.len() {
                return Ok(false);
            }
            store.move_by(id, (index - from) as isize);
            store.save(ui)?;
            // Finish Android's drag dispatch before replacing the view tree.
            ui.after(0, |ui| ui.refresh())?;
        }
        _ => {}
    }
    Ok(true)
}
