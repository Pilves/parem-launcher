//! Keep one editable field across app/profile and provider updates. Results
//! are native ListView rows recycled by Android, including icon and metadata.
use super::{CLEAR, FIELD, LIST, Row, TIP, change, choose, input, set_query, submit};
use crate::{
    MATCH, Obj, Page, Result, Ui, WRAP, home_rules,
    omnibox::{Mode, format_hint},
};
use jni::objects::{JObjectArray, JValue};

const CURRENT: i32 = 2005;

// These are the drawer's values-w600dp / sw600dp-* reading widths.
// The launcher APK shares the strings and colors, but not AndroidX layouts.
fn side_padding(width: i32, height: i32) -> i32 {
    match width {
        1600.. if height >= 600 => 520,
        1200.. if height >= 600 => 360,
        840.. if height >= 600 => 200,
        600.. => 64,
        _ if width > height => 100.min((width - 240).max(0) / 2),
        _ => 0,
    }
}

fn large(ui: &Ui) -> f32 {
    if ui.state.width.min(ui.state.height) >= ui.dp(600) {
        32.
    } else {
        28.
    }
}

fn margin(ui: &Ui) -> i32 {
    let dp = |px: i32| (px as f32 / ui.state.density.max(0.1)).round() as i32;
    side_padding(dp(ui.state.width), dp(ui.state.height)) + 20
}

fn visible(ui: &mut Ui, view: &Obj, shown: bool) -> Result {
    ui.env.call_method(
        view,
        "setVisibility",
        "(I)V",
        &[JValue::Int(if shown { 0 } else { 8 })],
    )?;
    Ok(())
}

fn ellipsize(ui: &mut Ui, view: &Obj, lines: i32) -> Result {
    ui.env
        .call_method(view, "setMaxLines", "(I)V", &[JValue::Int(lines)])?;
    let end = ui
        .env
        .get_static_field(
            "android/text/TextUtils$TruncateAt",
            "END",
            "Landroid/text/TextUtils$TruncateAt;",
        )?
        .l()?;
    ui.env.call_method(
        view,
        "setEllipsize",
        "(Landroid/text/TextUtils$TruncateAt;)V",
        &[JValue::Object(&end)],
    )?;
    Ok(())
}

fn hint(ui: &mut Ui) -> Result<String> {
    if ui.state.page != Page::Drawer {
        return Ok(ui.s("search_apps"));
    }
    let open = ui.state.drawer.open;
    if ui.state.drawer.guidance || open >= 20 {
        return Ok(String::new());
    }
    let res = ui
        .env
        .call_method(
            ui.activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let package = ui
        .env
        .call_method(ui.activity, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    let key = ui.js("omnibox_hints")?;
    let kind = ui.js("array")?;
    let id = ui
        .env
        .call_method(
            &res,
            "getIdentifier",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[
                JValue::Object(&key),
                JValue::Object(&kind),
                JValue::Object(&package),
            ],
        )?
        .i()?;
    if id == 0 {
        return Ok(ui.s("search_apps"));
    }
    let items = JObjectArray::from(
        ui.env
            .call_method(
                &res,
                "getStringArray",
                "(I)[Ljava/lang/String;",
                &[JValue::Int(id)],
            )?
            .l()?,
    );
    let len = ui.env.get_array_length(&items)?;
    if len == 0 {
        return Ok(String::new());
    }
    let value = ui.env.get_object_array_element(&items, open % len)?;
    ui.str(&value)
}

pub(super) fn build(ui: &mut Ui) -> Result {
    let root = ui.column()?;
    let launch = ui.state.page == Page::Drawer;
    let compact = ui.state.height < ui.dp(550) || ui.state.height < ui.state.width;
    let header = ui.column()?;
    let margin = margin(ui);
    let top = if compact {
        8
    } else if launch {
        56
    } else {
        24
    };
    ui.pad(&header, margin, top, margin, 8)?;
    if !launch {
        let title = match ui.state.page {
            Page::Hidden => ui.s("hidden_apps"),
            _ if !ui.state.picker_title.is_empty() => ui.state.picker_title.clone(),
            _ => ui.s("select_app"),
        };
        let title = ui.title(&title, large(ui))?;
        ui.env.call_method(
            &title,
            "setAccessibilityHeading",
            "(Z)V",
            &[JValue::Bool(1)],
        )?;
        ui.pad(&title, 0, 0, 0, 8)?;
        ui.add(&header, &title, MATCH, WRAP)?;
        let current = ui.text("", 14.)?;
        ui.set_id(&current, CURRENT)?;
        ui.color(&current, ui.state.muted)?;
        ui.pad(&current, 0, 0, 0, 8)?;
        visible(ui, &current, false)?;
        ui.add(&header, &current, MATCH, WRAP)?;
    }
    let search = ui.row()?;
    ui.gravity(&search, 16)?;
    let surface = ui
        .env
        .new_object("android/graphics/drawable/GradientDrawable", "()V", &[])?;
    let color = if ui.state.eink {
        ui.state.surface
    } else if ui.state.dark {
        0xff222120_u32 as i32
    } else {
        0xffece8e0_u32 as i32
    };
    ui.env
        .call_method(&surface, "setColor", "(I)V", &[JValue::Int(color)])?;
    if ui.state.eink {
        ui.env.call_method(
            &surface,
            "setStroke",
            "(II)V",
            &[JValue::Int(ui.dp(1).max(1)), JValue::Int(ui.state.fg)],
        )?;
    }
    ui.env.call_method(
        &surface,
        "setCornerRadius",
        "(F)V",
        &[JValue::Float(ui.dp(16) as f32)],
    )?;
    ui.env.call_method(
        &search,
        "setBackground",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[JValue::Object(&surface)],
    )?;
    let title = hint(ui)?;
    let initial = ui.state.drawer.query.clone();
    let edit = ui.edit(&title, &initial)?;
    ui.set_id(&edit, FIELD)?;
    // Match AppSearchText. A keyboard should not replace a partial app name
    // or an expression with a learned suggestion when the user presses Enter.
    const TEXT: i32 = 1;
    const CAP_SENTENCES: i32 = 0x4000;
    const NO_SUGGESTIONS: i32 = 0x80000;
    ui.env.call_method(
        &edit,
        "setInputType",
        "(I)V",
        &[JValue::Int(TEXT | CAP_SENTENCES | NO_SUGGESTIONS)],
    )?;
    let filter = ui.env.new_object(
        "android/text/InputFilter$LengthFilter",
        "(I)V",
        &[JValue::Int(super::MAX_QUERY)],
    )?;
    let filters = ui
        .env
        .new_object_array(1, "android/text/InputFilter", filter)?;
    ui.env.call_method(
        &edit,
        "setFilters",
        "([Landroid/text/InputFilter;)V",
        &[JValue::Object(&filters)],
    )?;
    ui.env.call_method(
        &edit,
        "setTextSize",
        "(F)V",
        &[JValue::Float(large(ui) * ui.state.scale)],
    )?;
    ui.env.call_method(
        &edit,
        "setBackground",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[JValue::Object(&Obj::null())],
    )?;
    ui.env
        .call_method(&edit, "setMinimumHeight", "(I)V", &[JValue::Int(ui.dp(48))])?;
    ui.env
        .call_method(&edit, "setImeOptions", "(I)V", &[JValue::Int(3)])?;
    ui.env.call_method(
        &edit,
        "setHintTextColor",
        "(I)V",
        &[JValue::Int(ui.state.muted)],
    )?;
    ui.env
        .call_method(&edit, "setSingleLine", "(Z)V", &[JValue::Bool(1)])?;
    ui.env.call_method(
        &edit,
        "setSelection",
        "(I)V",
        &[JValue::Int(initial.encode_utf16().count() as i32)],
    )?;
    ui.pad(&edit, 14, 8, 6, 8)?;
    ui.gravity(&edit, ui.state.drawer.align | 16)?;
    let purpose = ui.s("search_apps");
    ui.describe(&edit, &purpose)?;
    ui.on_change(&edit, |ui, text| change(ui, text, true))?;
    ui.on_edit(&edit, |ui| submit(ui, false))?;
    ui.weight(&search, &edit, 0, WRAP, 1.)?;
    let clear = ui.text("×", 22.)?;
    ui.gravity(&clear, 17)?;
    ui.set_id(&clear, CLEAR)?;
    let meaning = ui.s(if launch {
        "drawer_clear_query"
    } else {
        "picker_clear_search"
    });
    ui.describe(&clear, &meaning)?;
    ui.on_click(&clear, |ui| {
        set_query(ui, "", false)?;
        let edit = ui.find(FIELD)?;
        if !edit.is_null() {
            ui.focus(&edit, true)?;
        }
        Ok(())
    })?;
    ui.add(&search, &clear, ui.dp(48), ui.dp(48))?;
    ui.add(&header, &search, MATCH, WRAP)?;
    let tip = ui.text("", if large(ui) > 28. { 20. } else { 18. })?;
    ellipsize(ui, &tip, if compact { 2 } else { 3 })?;
    ui.set_id(&tip, TIP)?;
    ui.color(&tip, ui.state.muted)?;
    ui.pad(&tip, 0, 8, 0, 8)?;
    ui.env.call_method(
        &tip,
        "setAccessibilityLiveRegion",
        "(I)V",
        &[JValue::Int(1)],
    )?;
    ui.env
        .call_method(&tip, "setMinimumHeight", "(I)V", &[JValue::Int(ui.dp(48))])?;
    ui.gravity(&tip, 0x800013)?;
    ui.on_click(&tip, |ui| submit(ui, true))?;
    ui.add(&header, &tip, MATCH, WRAP)?;
    // Share a short landscape window with the result list. The header can
    // scroll to the search field at large system font sizes.
    if compact && !launch {
        let scroll = ui.scroll(&header)?;
        ui.weight(&root, &scroll, MATCH, 0, 1.)?;
    } else {
        ui.add(&root, &header, MATCH, WRAP)?;
    }
    let list = ui.view("android/widget/ListView")?;
    ui.set_id(&list, LIST)?;
    ui.env.call_method(
        &list,
        "setDivider",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[JValue::Object(&Obj::null())],
    )?;
    ui.env
        .call_method(&list, "setClipToPadding", "(Z)V", &[JValue::Bool(0)])?;
    ui.env.call_method(
        &list,
        "setVerticalFadingEdgeEnabled",
        "(Z)V",
        &[JValue::Bool(1)],
    )?;
    ui.env.call_method(
        &list,
        "setFadingEdgeLength",
        "(I)V",
        &[JValue::Int(ui.dp(20))],
    )?;
    ui.pad(
        &list,
        margin - 20,
        if !compact && launch { 36 } else { 0 },
        margin - 20,
        48,
    )?;
    // A single adapter retains the recycled view pool as the query changes.
    ui.adapter(&list, 0, bind)?;
    ui.on_item_click(&list, |ui, pos| select(ui, pos, false))?;
    ui.on_item_long(&list, |ui, pos| select(ui, pos, true))?;
    ui.on_touch(&list, input::touch)?;
    ui.weight(&root, &list, MATCH, 0, 1.)?;
    input::focus(ui, &root)?;
    ui.show(&root)
}

fn select(ui: &mut Ui, pos: i32, long: bool) -> Result {
    if let Some(row) = ui.state.drawer.rows.get(pos as usize).cloned() {
        choose(ui, row, long)?;
    }
    Ok(())
}

fn picker_selection(ui: &mut Ui) -> Option<String> {
    let selected = ui.state.picker_current.as_ref()?;
    if selected.package.is_empty() || selected.private {
        return None;
    }
    let flags: Vec<_> = ui
        .state
        .drawer
        .apps
        .iter()
        .map(|row| {
            let app = &row.app;
            i32::from(app.package == selected.package)
                | (i32::from(app.activity == selected.activity) << 1)
                | (i32::from(app.user == selected.user) << 2)
                | (i32::from(app.user == ui.state.user) << 3)
        })
        .collect();
    let pos = home_rules::picker_index(&flags, !selected.activity.is_empty(), true);
    let item = ui.state.drawer.apps.get(pos as usize)?;
    let mut label = format!("\u{2068}{}\u{2069}", item.title);
    if item.app.user != ui.state.user {
        label.push_str(" · ");
        label.push_str(&ui.s("a11y_work_profile"));
    }
    Some(format_hint(&ui.s("picker_current_app"), &[&label]))
}

pub(super) fn publish(ui: &mut Ui, text: &str) -> Result {
    let list = ui.find(LIST)?;
    if list.is_null() {
        return Ok(());
    }
    let clear = ui.find(CLEAR)?;
    visible(ui, &clear, !ui.state.drawer.query.is_empty())?;
    let tip = ui.find(TIP)?;
    ui.set_text(&tip, text)?;
    visible(ui, &tip, !text.is_empty())?;
    let clickable = !matches!(ui.state.drawer.mode, Mode::Apps | Mode::PendingRates);
    ui.env.call_method(
        &tip,
        "setClickable",
        "(Z)V",
        &[JValue::Bool(u8::from(clickable))],
    )?;
    if ui.state.page == Page::Picker {
        let current = ui.find(CURRENT)?;
        let name = picker_selection(ui);
        visible(ui, &current, name.is_some())?;
        if let Some(label) = name {
            ui.set_text(&current, &label)?;
        }
    }
    let count = ui.state.drawer.rows.len() as i32;
    if ui.state.drawer.dirty {
        ui.update_adapter(&list, count)?;
        ui.state.drawer.dirty = false;
    }
    ui.rows(|ui| {
        if ui.state.page != Page::Drawer && !ui.state.drawer.query.trim().is_empty() {
            ui.after(300, move |ui| {
                let field = ui.find(FIELD)?;
                if field.is_null() {
                    return Ok(());
                }
                let message = format_hint(&ui.s("picker_result_count"), &[&count.to_string()]);
                let message = ui.js(&message)?;
                ui.env.call_method(
                    field,
                    "announceForAccessibility",
                    "(Ljava/lang/CharSequence;)V",
                    &[JValue::Object(&message)],
                )?;
                Ok(())
            })?;
        }
        Ok(())
    })?;
    if ui.state.drawer.reveal_space
        && let Some(index) = ui
            .state
            .drawer
            .rows
            .iter()
            .position(|row| matches!(row, Row::Space { locked: false, .. }))
    {
        ui.state.drawer.reveal_space = false;
        ui.env.call_method(
            &list,
            "setSelectionFromTop",
            "(II)V",
            &[JValue::Int(index as i32), JValue::Int(0)],
        )?;
    }
    Ok(())
}

fn new_row<'j>(ui: &mut Ui<'_, 'j>) -> Result<Obj<'j>> {
    let root = ui.row()?;
    ui.pad(&root, 20, 12, 20, 12)?;
    ui.gravity(&root, 16)?;
    ui.env
        .call_method(&root, "setMinimumHeight", "(I)V", &[JValue::Int(ui.dp(48))])?;
    let icon = ui.view("android/widget/ImageView")?;
    ui.pad(&icon, 0, 0, 8, 0)?;
    ui.add(&root, &icon, ui.dp(28), ui.dp(20))?;
    let title = ui.title("", large(ui))?;
    ui.gravity(&title, ui.state.drawer.align | 16)?;
    ellipsize(
        ui,
        &title,
        if ui.state.page == Page::Drawer { 1 } else { 2 },
    )?;
    ui.weight(&root, &title, 0, WRAP, 1.)?;
    let detail = ui.text("", 14.)?;
    ui.color(&detail, ui.state.muted)?;
    ui.pad(&detail, 8, 2, 0, 2)?;
    ui.env.call_method(
        &detail,
        "setMaxWidth",
        "(I)V",
        &[JValue::Int(
            (ui.state.width - 2 * ui.dp(margin(ui))).max(0) / 3,
        )],
    )?;
    ellipsize(ui, &detail, 2)?;
    ui.add(&root, &detail, WRAP, WRAP)?;
    Ok(root)
}

fn child<'j>(ui: &mut Ui<'_, 'j>, root: &Obj, index: i32) -> Result<Obj<'j>> {
    ui.env
        .call_method(
            root,
            "getChildAt",
            "(I)Landroid/view/View;",
            &[JValue::Int(index)],
        )?
        .l()
}

fn bind<'j>(ui: &mut Ui<'_, 'j>, pos: i32, recycled: Obj<'j>) -> Result<Obj<'j>> {
    // A profile lock can invalidate rows while a layout pass is pending.
    // Never return the old label, icon or content description in that case.
    let Some(row) = ui.state.drawer.rows.get(pos as usize).cloned() else {
        return new_row(ui);
    };
    let root = if !recycled.is_null()
        && ui
            .env
            .is_instance_of(&recycled, "android/widget/LinearLayout")?
    {
        recycled
    } else {
        new_row(ui)?
    };
    let icon = child(ui, &root, 0)?;
    let title = child(ui, &root, 1)?;
    let detail = child(ui, &root, 2)?;
    let recent = matches!(row, Row::Recent);
    let (mut name, extra, app) = match row {
        Row::Recent => (ui.s("search_history_recent"), String::new(), None),
        Row::Query(text) => (
            format_hint(&ui.s("search_history_query"), &[text.trim()]),
            String::new(),
            None,
        ),
        Row::Space { locked, .. } => {
            let action = if locked {
                "private_space_unlock"
            } else if ui.state.drawer.query.trim().is_empty() {
                "private_space_lock"
            } else {
                "private_space_open"
            };
            (ui.s("private_space"), ui.s(action), None)
        }
        Row::App(index) => {
            let summary = super::results::detail(ui, index)?;
            let item = &ui.state.drawer.apps[index];
            let mut title = item.title.clone();
            if item.recent_install {
                title.push_str(" ✦");
            }
            (title, summary, Some(item.app.clone()))
        }
        Row::Shortcut { app, label, .. } => {
            let item = &ui.state.drawer.apps[app];
            (label, item.title.clone(), Some(item.app.clone()))
        }
    };
    let mut accessible = name.clone();
    if let Some(app) = &app
        && app.user != ui.state.user
    {
        name.insert_str(0, "• ");
        accessible.push_str(" · ");
        accessible.push_str(&ui.s(if app.private {
            "private_space"
        } else {
            "a11y_work_profile"
        }));
    }
    if !extra.is_empty() {
        accessible.push_str(" · ");
        accessible.push_str(&extra);
    }
    ui.describe(&root, &accessible)?;
    ui.env.call_method(
        &root,
        "setAccessibilityHeading",
        "(Z)V",
        &[JValue::Bool(u8::from(recent))],
    )?;
    ui.env.call_method(
        &title,
        "setTextSize",
        "(F)V",
        &[JValue::Float(
            ui.state.scale * if recent { 18. } else { large(ui) },
        )],
    )?;
    ui.color(&title, if recent { ui.state.muted } else { ui.state.fg })?;
    ui.set_text(&title, &name)?;
    ui.set_text(&detail, &extra)?;
    visible(ui, &detail, !extra.is_empty())?;
    // Always reset a recycled icon before binding another profile's app.
    ui.env.call_method(
        &icon,
        "setImageDrawable",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[JValue::Object(&Obj::null())],
    )?;
    visible(ui, &icon, ui.state.drawer.show_icons && app.is_some())?;
    if ui.state.drawer.show_icons
        && let Some(app) = app
    {
        ui.icon(&icon, &app)?;
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reading_width_responds_to_tablet_qualifiers() {
        assert_eq!(side_padding(411, 720), 0);
        assert_eq!(side_padding(800, 1200), 64);
        assert_eq!(side_padding(840, 600), 200);
        assert_eq!(side_padding(1200, 800), 360);
        assert_eq!(side_padding(1600, 1200), 520);
        assert_eq!(side_padding(1200, 480), 64);
        assert_eq!(side_padding(320, 270), 40);
    }
}
