//! A modal owns its callbacks until Android closes it. A child can be
//! dismissed independently while the parent keeps its edit fields and rows.
use crate::{Obj, Result, Ui};

impl Ui<'_, '_> {
    pub fn present(&mut self, dialog: &Obj) -> Result {
        crate::widgets::stop_editing(self)?;
        let listener = self.listener(0)?;
        self.env.call_method(
            dialog,
            "setOnDismissListener",
            "(Landroid/content/DialogInterface$OnDismissListener;)V",
            &[(&listener).into()],
        )?;
        self.state.dialogs.push(self.env.new_global_ref(dialog)?);
        if let Err(e) = self.env.call_method(dialog, "show", "()V", &[]) {
            let depth = self.state.dialogs.len();
            self.state.dialogs.pop();
            self.drop_modal(depth);
            self.state.on_dismiss.remove(&depth);
            return Err(e);
        }
        Ok(())
    }

    fn drop_modal(&mut self, depth: usize) {
        self.state.bindings.close_dialog(depth);
    }
    pub(super) fn pop_modal(&mut self) -> Result {
        let depth = self.state.dialogs.len();
        if self.state.dialogs.pop().is_none() {
            return Ok(());
        }
        self.drop_modal(depth);
        if let Some(action) = self.state.on_dismiss.remove(&depth) {
            action(self)?;
        }
        Ok(())
    }
    pub(crate) fn dismissed(&mut self) -> Result {
        self.pop_modal()?;
        if self.state.dialogs.is_empty() {
            if self.state.refresh_pending {
                self.refresh()?;
            } else if self.state.page == crate::Page::Onboarding {
                crate::onboarding::refresh_rows(self)?;
            }
        }
        Ok(())
    }
    pub fn dismiss(&mut self) -> Result {
        if let Some(dialog) = self.state.dialogs.last() {
            self.env.call_method(dialog, "dismiss", "()V", &[])?;
            self.dismissed()?;
        }
        Ok(())
    }
    pub(crate) fn dismiss_all(&mut self) -> Result {
        while let Some(dialog) = self.state.dialogs.last() {
            self.env.call_method(dialog, "dismiss", "()V", &[])?;
            self.pop_modal()?;
        }
        Ok(())
    }
}
