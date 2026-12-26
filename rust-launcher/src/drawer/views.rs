//! Keep one editable field across app/profile and provider updates. Results
//! are native ListView rows recycled by Android, including icon and metadata.
use super::{CLEAR, FIELD, LIST, Row, TIP, change, choose, input, set_query, submit};
use crate::{
    MATCH, Obj, Page, Result, Ui, WRAP,
    omnibox::{Mode, format_hint},
};
use jni::objects::{JObjectArray, JValue};

const CURRENT: i32 = 2005;
const START: i32 = 0x800003;
const END: i32 = 0x800005;

// These are Kotlin's drawer values-w600dp / sw600dp-* reading widths.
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

/// With only a gravity, Android puts each text on the side its own direction
/// starts from. Keep names in another script on the side the user chose. The
/// remaining choices, centre and the old absolute sides, need no help.
fn text_alignment(align: i32) -> i32 {
    match align {
        START => 5, // VIEW_START
        END => 6,   // VIEW_END
        _ => 1,     // GRAVITY
    }
}

fn keep_side(ui: &mut Ui, view: &Obj, align: i32) -> Result {
    ui.env
        .call_method(
            view,
            "setTextAlignment",
            "(I)V",
            &[JValue::Int(text_alignment(align))],
        )?
        .v()
}

/// Text without letters, such as a sum or a phone number, would follow a
/// right-to-left phone and show its parts in reverse. Words still decide.
fn left_to_right_numbers(ui: &mut Ui, view: &Obj) -> Result {
    const FIRST_STRONG_LTR: i32 = 6;
    ui.env
        .call_method(
            view,
            "setTextDirection",
            "(I)V",
            &[JValue::Int(FIRST_STRONG_LTR)],
        )?
        .v()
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
    if ui.state.page == Page::Hidden {
        return Ok(ui.s("menu_hidden_search"));
    }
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
    // An app search is no form. Without this, every opening asks the phone's
    // autofill service to read the screen. 8 covers everything inside too.
    ui.env
        .call_method(&root, "setImportantForAutofill", "(I)V", &[JValue::Int(8)])?;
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
    if ui.state.page == Page::Picker {
        let title = if ui.state.picker_title.is_empty() {
            ui.s("select_app")
        } else {
            ui.state.picker_title.clone()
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
    // Match AppSearchText. A keyboard should not replace a partial app name
    // or an expression with a learned suggestion when the user presses Enter.
    const TEXT: i32 = 1;
    const CAP_SENTENCES: i32 = 0x4000;
    const NO_SUGGESTIONS: i32 = 0x80000;
    let input = TEXT | CAP_SENTENCES | NO_SUGGESTIONS;
    let edit = ui.edit_with_input(&title, &initial, large(ui), Some(input))?;
    ui.set_id(&edit, FIELD)?;
    // The Rust snapshot owns restoration. A second restore by Android after
    // the TextWatcher is attached would count as fresh typing and can launch.
    ui.env
        .call_method(&edit, "setSaveEnabled", "(Z)V", &[false.into()])?;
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
        "setBackground",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[JValue::Object(&Obj::null())],
    )?;
    ui.env
        .call_method(&edit, "setImeOptions", "(I)V", &[JValue::Int(3)])?;
    ui.pad(&edit, 14, 8, 6, 8)?;
    ui.gravity(&edit, ui.state.drawer.align | 16)?;
    keep_side(ui, &edit, ui.state.drawer.align)?;
    left_to_right_numbers(ui, &edit)?;
    let purpose = if ui.state.page == Page::Hidden {
        title
    } else {
        ui.s("search_apps")
    };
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
    ui.gravity(&tip, START | 16)?;
    keep_side(ui, &tip, START)?;
    left_to_right_numbers(ui, &tip)?;
    ui.on_click(&tip, |ui| submit(ui, true))?;
    ui.add(&header, &tip, MATCH, WRAP)?;
    // Share a short landscape window with the result list. The header can
    // scroll to the search field at large system font sizes. A tablet on its
    // side has room for both, and there half a page would stay empty.
    if ui.state.height < ui.dp(550) && !launch {
        let scroll = ui.scroll(&header)?;
        ui.weight(&root, &scroll, MATCH, 0, 1.)?;
    } else {
        ui.add(&root, &header, MATCH, WRAP)?;
    }
    // Start search while Android can still prepare the keyboard alongside
    // the list. Both are attached before the first traversal.
    input::show(ui, &root, &edit)?;
    let list = ui.view("android/widget/ListView")?;
    ui.set_id(&list, LIST)?;
    // The scrollbar starts a fade even when a search leaves one result.
    ui.env.call_method(
        &list,
        "setVerticalScrollBarEnabled",
        "(Z)V",
        &[JValue::Bool(0)],
    )?;
    ui.env.call_method(
        &list,
        "setDivider",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[JValue::Object(&Obj::null())],
    )?;
    ui.env
        .call_method(&list, "setClipToPadding", "(Z)V", &[JValue::Bool(0)])?;
    // Fading a translucent list can stall the first drawer frame while
    // Android resizes it for the keyboard. Keep the effect in pickers.
    ui.env.call_method(
        &list,
        "setVerticalFadingEdgeEnabled",
        "(Z)V",
        &[(!launch).into()],
    )?;
    if !launch {
        ui.env.call_method(
            &list,
            "setFadingEdgeLength",
            "(I)V",
            &[JValue::Int(ui.dp(20))],
        )?;
    }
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
    ui.on_motion(&list, input::touch)?;
    ui.weight(&root, &list, MATCH, 0, 1.)
}

fn select(ui: &mut Ui, pos: i32, long: bool) -> Result {
    if let Some(row) = ui.state.drawer.rows.get(pos as usize).cloned() {
        choose(ui, row, long)?;
    }
    Ok(())
}

fn picker_selection(ui: &mut Ui) -> Option<String> {
    let selected = ui.state.picker_current.as_ref()?;
    let rows = &ui.state.drawer.apps;
    let pos = selected.index(rows.iter().map(|row| &row.app), ui.state.user)?;
    let item = rows.get(pos)?;
    let mut label = format!("\u{2068}{}\u{2069}", item.title);
    if item.app.user != ui.state.user {
        label.push_str(" · ");
        label.push_str(&ui.s("a11y_work_profile"));
    }
    Some(format_hint(&ui.s("picker_current_app"), &[&label]))
}

/// The selected app belongs to the whole snapshot, independent of the filter.
pub(super) fn show_selection(ui: &mut Ui) -> Result {
    if ui.state.page == Page::Picker {
        let current = ui.find(CURRENT)?;
        let name = picker_selection(ui);
        visible(ui, &current, name.is_some())?;
        if let Some(label) = name {
            ui.set_text(&current, &label)?;
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Header {
    clear: bool,
    text: String,
    clickable: bool,
}

impl Header {
    fn new(query: &str, text: String, mode: &Mode) -> Self {
        Self {
            clear: !query.is_empty(),
            text,
            clickable: !matches!(mode, Mode::Apps | Mode::PendingRates),
        }
    }
}

// setText also invalidates the live region. Provider replies and edits with
// the same hint must not cause another measurement or spoken announcement.
fn publish_header(ui: &mut Ui, next: Header) -> Result {
    let old = ui.state.drawer.header.as_ref();
    if old == Some(&next) {
        return Ok(());
    }
    let clear = old.is_none_or(|h| h.clear != next.clear);
    let text = old.map_or("", |h| &h.text) != next.text;
    let visibility = old.is_none_or(|h| h.text.is_empty() != next.text.is_empty());
    let click = old.is_none_or(|h| h.clickable != next.clickable);
    if clear {
        let view = ui.find(CLEAR)?;
        visible(ui, &view, next.clear)?;
    }
    if text || visibility || click {
        let tip = ui.find(TIP)?;
        if text {
            ui.set_text(&tip, &next.text)?;
        }
        if visibility {
            visible(ui, &tip, !next.text.is_empty())?;
        }
        if click {
            ui.env.call_method(
                &tip,
                "setClickable",
                "(Z)V",
                &[JValue::Bool(u8::from(next.clickable))],
            )?;
        }
    }
    ui.state.drawer.header = Some(next);
    Ok(())
}

/// How many results to announce. In the app list the line above them is
/// spoken instead when there is one.
fn spoken_count(page: Page, rows: &[Row], hint: &str) -> Option<usize> {
    if page != Page::Drawer {
        return Some(rows.len());
    }
    let apps = rows.iter().filter(|r| matches!(r, Row::App(_))).count();
    (hint.is_empty() && apps > 0).then_some(apps)
}

pub(super) fn publish(ui: &mut Ui, text: String, scroll_to_start: bool) -> Result {
    let list = ui.find(LIST)?;
    if list.is_null() {
        return Ok(());
    }
    let drawer = &ui.state.drawer;
    let spoken = spoken_count(ui.state.page, &drawer.rows, &text);
    publish_header(ui, Header::new(&drawer.query, text, &drawer.mode))?;
    let count = ui.state.drawer.rows.len() as i32;
    if ui.state.drawer.dirty {
        ui.update_adapter(&list, count)?;
        ui.state.drawer.dirty = false;
    }
    // Opening a new group also drops the count of the previous letter.
    ui.rows(|ui| {
        let Some(count) = spoken else {
            return Ok(());
        };
        if ui.state.drawer.query.trim().is_empty() {
            return Ok(());
        }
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
        })
    })?;
    if std::mem::take(&mut ui.state.drawer.reveal_space) {
        // ListView may restore its previous position while handling a new
        // adapter count. Recheck the target after that layout, using the
        // current rows in case a profile changed while the post was queued.
        let edit = ui.state.drawer.edit;
        ui.after(0, move |ui| {
            let drawer = &ui.state.drawer;
            if ui.state.resumed
                && drawer.edit == edit
                && let Some(index) = drawer
                    .rows
                    .iter()
                    .position(|row| matches!(row, Row::Space { locked: false, .. }))
            {
                let list = ui.find(LIST)?;
                if !list.is_null() {
                    ui.env.call_method(
                        &list,
                        "setSelectionFromTop",
                        "(II)V",
                        &[JValue::Int(index as i32), JValue::Int(0)],
                    )?;
                }
            }
            Ok(())
        })?;
    } else if scroll_to_start
        && (ui
            .env
            .call_method(&list, "canScrollList", "(I)Z", &[(-1).into()])?
            .z()?
            || ui
                .env
                .call_method(&list, "getSelectedItemPosition", "()I", &[])?
                .i()?
                > 0)
    {
        // setSelectionFromTop requests a layout even at the top. Only
        // reset after scrolling or moving the selection with hardware keys.
        ui.env
            .call_method(&list, "setSelectionFromTop", "(II)V", &[0.into(), 0.into()])?;
    }
    Ok(())
}

fn plain_app(item: &super::Item, user: i32, icons: bool) -> bool {
    !icons && item.app.user == user && !item.app.private && item.weight <= 0 && item.opens <= 0
}

fn app_title(item: &super::Item) -> String {
    let mut name = item.title.clone();
    if item.recent_install {
        name.push_str(" ✦");
    }
    name
}

fn format_title(ui: &mut Ui, title: &Obj) -> Result {
    ui.gravity(title, ui.state.drawer.align | 16)?;
    keep_side(ui, title, ui.state.drawer.align)?;
    left_to_right_numbers(ui, title)?;
    ellipsize(ui, title, if ui.state.page == Page::Drawer { 1 } else { 2 })
}

// The common case needs only one TextView. It owns no row-specific listeners,
// content descriptions or drawables. ListView dispatches clicks by position.
fn bind_plain<'j>(ui: &mut Ui<'_, 'j>, recycled: Obj<'j>, name: &str) -> Result<Obj<'j>> {
    if !recycled.is_null() {
        ui.set_text(&recycled, name)?;
        return Ok(recycled);
    }
    let view = ui.title(name, large(ui))?;
    format_title(ui, &view)?;
    ui.pad(&view, 20, 12, 20, 12)?;
    ui.env
        .call_method(&view, "setMinimumHeight", "(I)V", &[ui.dp(48).into()])?;
    Ok(view)
}

fn new_row<'j>(ui: &mut Ui<'_, 'j>) -> Result<Obj<'j>> {
    let root = ui.row()?;
    ui.pad(&root, 20, 12, 20, 12)?;
    ui.gravity(&root, 16)?;
    ui.env
        .call_method(&root, "setMinimumHeight", "(I)V", &[JValue::Int(ui.dp(48))])?;
    // The icon preference is fixed for the lifetime of this adapter.
    if ui.state.drawer.show_icons {
        let icon = ui.view("android/widget/ImageView")?;
        ui.pad(&icon, 0, 0, 8, 0)?;
        ui.add(&root, &icon, ui.dp(28), ui.dp(20))?;
    }
    let title = ui.title("", large(ui))?;
    format_title(ui, &title)?;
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
    let rich = !recycled.is_null()
        && ui
            .env
            .is_instance_of(&recycled, "android/widget/LinearLayout")?;
    let icons = ui.state.drawer.show_icons;
    // A row can gain a usage badge after a worker reply. Promote a plain
    // view when needed and keep reusing rich ones in mixed result sets.
    if !rich && let Row::App(index) = &row {
        let item = &ui.state.drawer.apps[*index];
        if plain_app(item, ui.state.user, icons) {
            let name = app_title(item);
            return bind_plain(ui, recycled, &name);
        }
    }
    let root = if rich { recycled } else { new_row(ui)? };
    let title = child(ui, &root, i32::from(icons))?;
    let detail = child(ui, &root, i32::from(icons) + 1)?;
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
            (app_title(item), summary, Some(index))
        }
        Row::Shortcut { app, label, .. } => {
            let item = &ui.state.drawer.apps[app];
            (label, item.title.clone(), Some(app))
        }
    };
    let mut accessible = name.clone();
    if let Some(index) = app
        && let app = &ui.state.drawer.apps[index].app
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
    if icons {
        let icon = child(ui, &root, 0)?;
        // icon() always sets a drawable or null, even on a failed lookup.
        // Non-app rows also have to clear a previous profile's icon.
        if let Some(index) = app {
            // Lend the row's app instead of cloning its strings on every bind.
            // Binding an icon never reads the drawer's apps.
            let app = std::mem::take(&mut ui.state.drawer.apps[index].app);
            let bound = ui.icon(&icon, &app);
            ui.state.drawer.apps[index].app = app;
            bound?;
        } else {
            ui.env.call_method(
                &icon,
                "setImageDrawable",
                "(Landroid/graphics/drawable/Drawable;)V",
                &[JValue::Object(&Obj::null())],
            )?;
        }
        visible(ui, &icon, app.is_some())?;
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_rows_never_hide_metadata_or_profile_indicators() {
        let mut item = super::super::Item {
            app: crate::App::default(),
            title: "Calendar".into(),
            recent_install: true,
            detail: None,
            weight: 0,
            opens: 0,
        };
        assert!(plain_app(&item, 0, false));
        assert_eq!(app_title(&item), "Calendar ✦");
        assert!(!plain_app(&item, 0, true));
        assert!(!plain_app(&item, 10, false));
        item.app.private = true;
        assert!(!plain_app(&item, 0, false));
        item.app.private = false;
        item.weight = 1;
        assert!(!plain_app(&item, 0, false));
        item.weight = 0;
        item.opens = 1;
        assert!(!plain_app(&item, 0, false));
    }

    #[test]
    fn live_hint_tracks_visibility_and_actions_independently_of_the_edit() {
        let apps = |query| Header::new(query, String::new(), &Mode::Apps);
        assert_eq!(apps("C"), apps("Ca"));
        assert_ne!(apps(""), apps(" "));
        let shown = |mode| Header::new("x", "hint".into(), &mode);
        assert_ne!(apps("x"), shown(Mode::Apps));
        assert_eq!(shown(Mode::Apps), shown(Mode::PendingRates));
        assert_ne!(shown(Mode::PendingRates), shown(Mode::Copy("1".into())));
        assert_eq!(shown(Mode::Search), shown(Mode::Hidden));
    }

    #[test]
    fn the_app_list_counts_apps_only_without_another_message() {
        let rows = [Row::App(3), Row::App(5), Row::Query("x".into())];
        assert_eq!(spoken_count(Page::Drawer, &rows, ""), Some(2));
        assert_eq!(spoken_count(Page::Drawer, &rows, "Settings"), None);
        assert_eq!(spoken_count(Page::Drawer, &[], ""), None);
        assert_eq!(spoken_count(Page::Picker, &[], "None"), Some(0));
        assert_eq!(spoken_count(Page::Hidden, &rows[..1], ""), Some(1));
    }

    #[test]
    fn the_chosen_side_wins_over_the_script_of_a_name() {
        const LEFT: i32 = 3;
        const CENTER: i32 = 17;
        assert_eq!([START, END, CENTER, LEFT].map(text_alignment), [5, 6, 1, 1]);
    }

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
