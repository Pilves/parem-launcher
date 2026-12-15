//! A searchable list of apps in a sheet of its own: tick several, or pick one.
use super::{
    Check, SIDE, Sheet, body, call, check_widget, configuration, feedback, heading, set_drawable,
    widget,
};
use crate::{MATCH, Obj, Result, Ui, WRAP, home_rules};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

const LIST: i32 = 9010;
const SEARCH: i32 = 9011;
const CLEAR: i32 = 9012;
/// A tick moves its row to the other group, so a double tap would hit whatever took its place.
const DOUBLE_TAP: Duration = Duration::from_millis(400);

type Done = Rc<dyn Fn(&mut Ui, Vec<String>) -> Result>;
type Shared = Rc<RefCell<Picker>>;

/// Entries are (id, label) and keep the order given. Ids come back in the order they were ticked.
pub(crate) struct Checklist {
    title: String,
    entries: Vec<(String, String)>,
    selected: Vec<String>,
    max: Option<(usize, String)>,
    single: bool,
}

impl Checklist {
    pub(crate) fn new(title: &str, entries: Vec<(String, String)>) -> Self {
        Self {
            title: title.to_owned(),
            entries,
            selected: Vec::new(),
            max: None,
            single: false,
        }
    }
    pub(crate) fn selected(mut self, ids: Vec<String>) -> Self {
        self.selected = ids;
        self
    }
    /// Refuses a tick past `count` and shows `toast` instead.
    pub(crate) fn max(mut self, count: usize, toast: &str) -> Self {
        self.max = Some((count, toast.to_owned()));
        self
    }
    /// One tap picks an app and closes the sheet. There are no ticks and no buttons.
    pub(crate) fn single(mut self) -> Self {
        self.single = true;
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    Ticked,
    Others,
    Nothing { besides: bool },
    App(usize),
}

#[derive(Debug, PartialEq)]
enum Tap {
    Ignored,
    Full,
    Changed,
}

struct Picker {
    entries: Vec<(String, String)>,
    ticked: Vec<String>,
    max: Option<(usize, String)>,
    single: bool,
    query: String,
    lines: Vec<Line>,
    last: Option<Instant>,
    typed: u32,
}

impl Picker {
    fn new(list: Checklist) -> Self {
        let mut picker = Self {
            entries: list.entries,
            ticked: list.selected,
            max: list.max,
            single: list.single,
            query: String::new(),
            lines: Vec::new(),
            last: None,
            typed: 0,
        };
        picker.rebuild();
        picker
    }
    /// Ticked apps stay in sight while the search narrows down the rest.
    fn rebuild(&mut self) {
        let query = self.query.trim().to_lowercase();
        let (mut ticked, mut others) = (Vec::new(), Vec::new());
        for (i, (id, label)) in self.entries.iter().enumerate() {
            if self.ticked.contains(id) {
                ticked.push(Line::App(i));
            } else if label.to_lowercase().contains(&query) {
                others.push(Line::App(i));
            }
        }
        if others.is_empty() {
            let besides = !self.single && !self.ticked.is_empty() && !query.is_empty();
            others.push(Line::Nothing { besides });
        }
        self.lines.clear();
        if !self.single {
            self.lines.push(Line::Ticked);
            self.lines.append(&mut ticked);
            self.lines.push(Line::Others);
        }
        self.lines.append(&mut others);
    }
    fn app(&self, position: i32) -> Option<&(String, String)> {
        match self.lines.get(usize::try_from(position).ok()?)? {
            Line::App(i) => self.entries.get(*i),
            _ => None,
        }
    }
    fn tap(&mut self, position: i32, now: Instant) -> Tap {
        let Some((id, _)) = self.app(position) else {
            return Tap::Ignored;
        };
        if self.last.is_some_and(|last| now - last < DOUBLE_TAP) {
            return Tap::Ignored;
        }
        if let Some(at) = self.ticked.iter().position(|ticked| ticked == id) {
            self.ticked.remove(at);
        } else if self
            .max
            .as_ref()
            .is_some_and(|(max, _)| self.ticked.len() >= *max)
        {
            return Tap::Full;
        } else {
            let id = id.clone();
            self.ticked.push(id);
        }
        self.last = Some(now);
        self.rebuild();
        Tap::Changed
    }
    fn shown(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| matches!(line, Line::App(_)))
            .count()
    }
}

fn line<'j>(
    ui: &mut Ui<'_, 'j>,
    picker: &Shared,
    position: i32,
    reused: Obj<'j>,
) -> Result<Obj<'j>> {
    let app = {
        let picker = picker.borrow();
        picker
            .app(position)
            .map(|(id, label)| (label.clone(), picker.ticked.contains(id), picker.single))
    };
    let Some((label, on, single)) = app else {
        return caption(ui, picker, position);
    };
    if single {
        if !reused.is_null() {
            ui.set_text(&reused, &label)?;
            return Ok(reused);
        }
        let size = body(ui)?;
        let view = widget(ui, "android/widget/TextView", &label, size)?;
        ui.pad(&view, SIDE, 14, SIDE, 14)?;
        return Ok(view);
    }
    if !reused.is_null() && ui.env.is_instance_of(&reused, "android/widget/CheckBox")? {
        ui.set_text(&reused, &label)?;
        ui.describe(&reused, &label)?;
        ui.set_checked(&reused, on)?;
        return Ok(reused);
    }
    // The list reports the tap. A check box that took it would flip by itself.
    let view = check_widget(ui, Check::Box(on), &label)?;
    ui.describe(&view, &label)?;
    ui.pad(&view, SIDE, 14, SIDE, 14)?;
    for method in ["setClickable", "setFocusable"] {
        call(ui, &view, method, "(Z)V", &[false.into()])?;
    }
    Ok(view)
}

fn caption<'j>(ui: &mut Ui<'_, 'j>, picker: &Shared, position: i32) -> Result<Obj<'j>> {
    let (line, count) = {
        let picker = picker.borrow();
        (
            picker.lines.get(position as usize).copied(),
            picker.ticked.len(),
        )
    };
    let text = match line {
        Some(Line::Ticked) => ui
            .s("picker_section_selected")
            .replace("%1$d", &count.to_string()),
        Some(Line::Others) => ui.s("a11y_all_apps"),
        Some(Line::Nothing { besides: true }) => ui.s("picker_no_other_apps_match"),
        _ => ui.s("no_apps_found"),
    };
    let view = ui.text(&text, 14.)?;
    ui.color(&view, ui.state.muted)?;
    ui.pad(&view, SIDE, 12, SIDE, 8)?;
    if matches!(line, Some(Line::Ticked | Line::Others)) {
        heading(ui, &view)?;
    }
    // A list does not treat a row as tappable once the row itself takes focus.
    call(ui, &view, "setFocusable", "(Z)V", &[true.into()])?;
    Ok(view)
}

/// Puts the current lines in the list without moving it.
fn show(ui: &mut Ui, list: &Obj, picker: &Shared) -> Result {
    let count = picker.borrow().lines.len() as i32;
    let first = ui
        .env
        .call_method(list, "getFirstVisiblePosition", "()I", &[])?
        .i()?;
    let child = ui
        .env
        .call_method(list, "getChildAt", "(I)Landroid/view/View;", &[0.into()])?
        .l()?;
    let top = if child.is_null() {
        0
    } else {
        ui.env.call_method(&child, "getTop", "()I", &[])?.i()?
    };
    let shared = Rc::clone(picker);
    ui.rows(|ui| {
        ui.adapter(list, count, move |ui, position, reused| {
            line(ui, &shared, position, reused)
        })
    })?;
    let place = [first.min(count - 1).into(), top.into()];
    call(ui, list, "setSelectionFromTop", "(II)V", &place)
}

fn search_row<'j>(ui: &mut Ui<'_, 'j>, picker: &Shared) -> Result<Obj<'j>> {
    let row = ui.row()?;
    ui.gravity(&row, 16)?;
    let hint = ui.s("search_apps");
    let size = body(ui)?;
    let edit = ui.edit(&hint, "")?;
    ui.apply_type(&edit, size)?;
    ui.set_id(&edit, SEARCH)?;
    set_drawable(ui, &edit, "setBackground", &Obj::null())?;
    ui.pad(&edit, SIDE, 4, SIDE, 8)?;
    ui.weight(&row, &edit, 0, WRAP, 1.)?;

    let clear = ui.s("search_history_clear");
    let clear = ui.text(&clear, size)?;
    ui.set_id(&clear, CLEAR)?;
    ui.gravity(&clear, 17)?;
    ui.pad(&clear, 8, 0, SIDE, 0)?;
    let target = ui.dp(48);
    for method in ["setMinimumHeight", "setMinimumWidth"] {
        call(ui, &clear, method, "(I)V", &[target.into()])?;
    }
    call(ui, &clear, "setVisibility", "(I)V", &[8.into()])?;
    ui.on_click(&clear, |ui| {
        let edit = ui.find(SEARCH)?;
        if edit.is_null() {
            Ok(())
        } else {
            ui.set_text(&edit, "")
        }
    })?;
    ui.add(&row, &clear, WRAP, WRAP)?;

    let picker = Rc::clone(picker);
    ui.on_change(&edit, move |ui, query| {
        let typed = {
            let mut picker = picker.borrow_mut();
            picker.query = query.clone();
            picker.rebuild();
            picker.typed = picker.typed.wrapping_add(1);
            picker.typed
        };
        let (list, edit, clear) = (ui.find(LIST)?, ui.find(SEARCH)?, ui.find(CLEAR)?);
        if list.is_null() || edit.is_null() || clear.is_null() {
            return Ok(());
        }
        show(ui, &list, &picker)?;
        let empty = query.is_empty();
        let visibility = if empty { 8 } else { 0 };
        call(ui, &clear, "setVisibility", "(I)V", &[visibility.into()])?;
        ui.pad(&edit, SIDE, 4, if empty { SIDE } else { 0 }, 8)?;
        let picker = Rc::clone(&picker);
        ui.after(400, move |ui| {
            let picker = picker.borrow();
            let edit = ui.find(SEARCH)?;
            if picker.typed != typed || edit.is_null() {
                return Ok(());
            }
            let count = picker.shown().to_string();
            let text = ui.s("picker_result_count").replace("%1$d", &count);
            let text = ui.js(&text)?;
            call(
                ui,
                &edit,
                "announceForAccessibility",
                "(Ljava/lang/CharSequence;)V",
                &[(&text).into()],
            )
        })
    })?;
    Ok(row)
}

fn list<'j>(ui: &mut Ui<'_, 'j>, picker: &Shared, done: &Done) -> Result<Obj<'j>> {
    let list = ui.view("android/widget/ListView")?;
    ui.set_id(&list, LIST)?;
    set_drawable(ui, &list, "setDivider", &Obj::null())?;
    call(ui, &list, "setDividerHeight", "(I)V", &[0.into()])?;
    let selector = feedback(ui, None)?;
    set_drawable(ui, &list, "setSelector", &selector)?;
    call(
        ui,
        &list,
        "setNestedScrollingEnabled",
        "(Z)V",
        &[true.into()],
    )?;
    show(ui, &list, picker)?;
    let picker = Rc::clone(picker);
    let done = Rc::clone(done);
    ui.on_item_click(&list, move |ui, position| {
        let single = picker.borrow().single;
        if single {
            let id = picker.borrow().app(position).map(|(id, _)| id.clone());
            if let Some(id) = id {
                ui.dismiss()?;
                done(ui, vec![id])?;
            }
            return Ok(());
        }
        let tap = picker.borrow_mut().tap(position, Instant::now());
        match tap {
            Tap::Ignored => Ok(()),
            Tap::Full => {
                let toast = picker.borrow().max.as_ref().map(|(_, toast)| toast.clone());
                ui.toast(&toast.unwrap_or_default())
            }
            Tap::Changed => {
                let list = ui.find(LIST)?;
                if list.is_null() {
                    Ok(())
                } else {
                    show(ui, &list, &picker)
                }
            }
        }
    })?;
    Ok(list)
}

/// Cancel and Continue stay visible above the keyboard.
fn actions<'j>(ui: &mut Ui<'_, 'j>, picker: &Shared, done: Done) -> Result<Obj<'j>> {
    let row = ui.row()?;
    ui.pad(&row, SIDE, 0, SIDE, 0)?;
    let size = body(ui)?;
    for (key, primary) in [("cancel", false), ("quiet_continue", true)] {
        let text = ui.s(key);
        let button = ui.button(&text, size)?;
        ui.describe(&button, &text)?;
        ui.gravity(&button, 17)?;
        if primary {
            ui.color(&button, ui.state.accent)?;
        }
        let picker = Rc::clone(picker);
        let done = Rc::clone(&done);
        ui.on_click(&button, move |ui| {
            let ids = picker.borrow().ticked.clone();
            ui.dismiss()?;
            if primary { done(ui, ids) } else { Ok(()) }
        })?;
        ui.weight(&row, &button, 0, WRAP, 1.)?;
    }
    Ok(row)
}

fn focus_search(ui: &mut Ui) -> Result {
    let manager = ui.service("accessibility")?;
    let exploring = ui
        .env
        .call_method(&manager, "isTouchExplorationEnabled", "()Z", &[])?
        .z()?;
    let hardware = configuration(ui.env, ui.activity, "keyboard")? != 1
        && configuration(ui.env, ui.activity, "hardKeyboardHidden")? != 2;
    let auto = ui.boolean("AUTO_SHOW_KEYBOARD", true);
    let mode = home_rules::picker_keyboard(exploring, auto, hardware);
    if mode == 0 {
        return Ok(());
    }
    let edit = ui.find(SEARCH)?;
    ui.focus(&edit, mode == 2)
}

impl Ui<'_, '_> {
    /// Opens over the current sheet. `done` gets the ticked ids; cancelling calls nothing.
    pub(crate) fn app_checklist(
        &mut self,
        list: Checklist,
        done: impl Fn(&mut Ui, Vec<String>) -> Result + 'static,
    ) -> Result {
        let done: Done = Rc::new(done);
        self.child_modal(|ui| {
            ui.raise(true, |ui, sheet: &mut Sheet| {
                sheet.title(ui, &list.title)?;
                let picker = Rc::new(RefCell::new(Picker::new(list)));
                let search = search_row(ui, &picker)?;
                sheet.view(ui, &search)?;
                let apps = self::list(ui, &picker, &done)?;
                // All spare height goes to the list. Without any, it keeps one row and the
                // whole sheet scrolls.
                let row = ui.dp(48);
                ui.weight(&sheet.column, &apps, MATCH, row, 1.)?;
                if !picker.borrow().single {
                    let actions = actions(ui, &picker, done)?;
                    sheet.view(ui, &actions)?;
                }
                Ok(())
            })?;
            focus_search(ui)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(list: Checklist) -> Picker {
        Picker::new(list)
    }
    fn apps() -> Checklist {
        let entries = ["Books", "Camera", "Maps"];
        Checklist::new(
            "",
            entries
                .map(|name| (name.to_lowercase(), name.to_owned()))
                .to_vec(),
        )
    }
    fn search(picker: &mut Picker, query: &str) {
        picker.query = query.to_owned();
        picker.rebuild();
    }
    fn later(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn ticked_apps_stay_in_sight_while_searching() {
        let mut picker = picker(apps().selected(vec!["maps".into()]));
        use Line::*;
        assert_eq!(picker.lines, [Ticked, App(2), Others, App(0), App(1)]);
        search(&mut picker, " CAM ");
        assert_eq!(picker.lines, [Ticked, App(2), Others, App(1)]);
        search(&mut picker, "zzz");
        assert_eq!(
            picker.lines,
            [Ticked, App(2), Others, Nothing { besides: true }]
        );
        assert_eq!(picker.shown(), 1);
    }

    #[test]
    fn single_choice_lists_apps_only() {
        let mut picker = picker(apps().single());
        assert_eq!(picker.lines, [Line::App(0), Line::App(1), Line::App(2)]);
        search(&mut picker, "zzz");
        assert_eq!(picker.lines, [Line::Nothing { besides: false }]);
        assert!(picker.app(0).is_none());
    }

    #[test]
    fn ids_come_back_in_the_order_they_were_ticked() {
        let mut picker = picker(apps().selected(vec!["maps".into()]));
        let start = Instant::now();
        assert_eq!(picker.tap(4, start), Tap::Changed); // Camera
        assert_eq!(picker.tap(4, later(start, 400)), Tap::Changed); // Books
        assert_eq!(picker.ticked, ["maps", "camera", "books"]);
        assert_eq!(picker.lines.last(), Some(&Line::Nothing { besides: false }));
    }

    #[test]
    fn a_double_tap_and_a_heading_change_nothing() {
        let mut picker = picker(apps());
        let start = Instant::now();
        assert_eq!(picker.tap(0, start), Tap::Ignored);
        assert_eq!(picker.tap(99, start), Tap::Ignored);
        assert_eq!(picker.tap(-1, start), Tap::Ignored);
        assert_eq!(picker.tap(2, start), Tap::Changed);
        assert_eq!(picker.tap(1, later(start, 399)), Tap::Ignored);
        assert_eq!(picker.ticked, ["books"]);
    }

    #[test]
    fn a_full_list_still_lets_go_of_an_app() {
        let mut picker = picker(apps().max(1, "full").selected(vec!["books".into()]));
        let start = Instant::now();
        assert_eq!(picker.tap(3, start), Tap::Full);
        assert_eq!(picker.tap(1, later(start, 10)), Tap::Changed);
        assert!(picker.ticked.is_empty());
    }
}
