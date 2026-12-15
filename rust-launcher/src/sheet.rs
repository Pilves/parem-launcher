//! Bottom sheets: the one way this app shows a menu, a choice or a short form.
use crate::{Obj, Result, Ui};
use std::rc::Rc;

type Action = Rc<dyn Fn(&mut Ui) -> Result>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    Box(bool),
    Choice(bool),
}

/// One tappable line. It closes its sheet, then runs its action, unless it keeps the sheet open.
pub(crate) struct Row {
    text: String,
    summary: Option<String>,
    check: Option<Check>,
    dimmed: bool,
    destructive: bool,
    primary: bool,
    keep_open: bool,
}

impl Row {
    pub(crate) fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            summary: None,
            check: None,
            dimmed: false,
            destructive: false,
            primary: false,
            keep_open: false,
        }
    }
    pub(crate) fn summary(mut self, text: &str) -> Self {
        self.summary = Some(text.to_owned());
        self
    }
    /// A check box: any number of rows can be on.
    pub(crate) fn checked(mut self, on: bool) -> Self {
        self.check = Some(Check::Box(on));
        self
    }
    /// A radio button: one row of the group is on.
    pub(crate) fn choice(mut self, on: bool) -> Self {
        self.check = Some(Check::Choice(on));
        self
    }
    pub(crate) fn dimmed(mut self) -> Self {
        self.dimmed = true;
        self
    }
    pub(crate) fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
    pub(crate) fn primary(mut self) -> Self {
        self.primary = true;
        self
    }
    pub(crate) fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }
}

/// A searchable list of apps to tick. Entries are (id, label); ids come back in pick order.
pub(crate) struct Checklist {
    title: String,
    entries: Vec<(String, String)>,
    selected: Vec<String>,
    max: Option<(usize, String)>,
}

impl Checklist {
    pub(crate) fn new(title: &str, entries: Vec<(String, String)>) -> Self {
        Self {
            title: title.to_owned(),
            entries,
            selected: Vec::new(),
            max: None,
        }
    }
    pub(crate) fn selected(mut self, ids: Vec<String>) -> Self {
        self.selected = ids;
        self
    }
    /// Refuses a pick past `count` and shows `toast` instead.
    pub(crate) fn max(mut self, count: usize, toast: &str) -> Self {
        self.max = Some((count, toast.to_owned()));
        self
    }
}

pub(crate) struct Sheet<'j> {
    column: Obj<'j>,
    on_dismiss: Option<Action>,
}

impl<'j> Sheet<'j> {
    pub(crate) fn title(&mut self, _ui: &mut Ui<'_, 'j>, _text: &str) -> Result {
        Ok(())
    }
    pub(crate) fn message(&mut self, _ui: &mut Ui<'_, 'j>, _text: &str) -> Result {
        Ok(())
    }
    /// A gap and a caption that heads the rows below it.
    pub(crate) fn section(&mut self, _ui: &mut Ui<'_, 'j>, _text: &str) -> Result {
        Ok(())
    }
    pub(crate) fn gap(&mut self, _ui: &mut Ui<'_, 'j>) -> Result {
        Ok(())
    }
    pub(crate) fn view(&mut self, _ui: &mut Ui<'_, 'j>, _view: &Obj) -> Result {
        Ok(())
    }
    pub(crate) fn row(
        &mut self,
        ui: &mut Ui<'_, 'j>,
        _row: Row,
        _action: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result<Obj<'j>> {
        ui.row()
    }
    /// Runs however the sheet closes: a row, Back, a tap outside or a drag.
    pub(crate) fn on_dismiss(&mut self, action: impl Fn(&mut Ui) -> Result + 'static) {
        self.on_dismiss = Some(Rc::new(action));
    }
}

impl<'j> Ui<'_, 'j> {
    /// Shows a sheet in place of any that is open.
    pub(crate) fn sheet(
        &mut self,
        build: impl FnOnce(&mut Self, &mut Sheet<'j>) -> Result,
    ) -> Result {
        let mut sheet = Sheet {
            column: self.column()?,
            on_dismiss: None,
        };
        build(self, &mut sheet)
    }
    /// Shows a sheet over the open one. Closing it returns there.
    pub(crate) fn child_sheet(
        &mut self,
        build: impl FnOnce(&mut Self, &mut Sheet<'j>) -> Result,
    ) -> Result {
        self.sheet(build)
    }
    /// Opens over the current sheet. `done` gets the ticked ids; cancelling calls nothing.
    pub(crate) fn app_checklist(
        &mut self,
        _list: Checklist,
        _done: impl Fn(&mut Ui, Vec<String>) -> Result + 'static,
    ) -> Result {
        Ok(())
    }
}
