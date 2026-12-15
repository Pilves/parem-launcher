//! A modal owns its callbacks until Android closes it. A child can be
//! dismissed independently while the parent keeps its edit fields and rows.
use crate::{Group, MATCH, Obj, Result, Ui, WRAP};

impl Ui<'_, '_> {
    pub fn present(&mut self, dialog: &Obj) -> Result {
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

    pub fn dialog(&mut self, title: &str, content: &Obj) -> Result {
        let dialog = self.env.new_object(
            "android/app/Dialog",
            "(Landroid/content/Context;)V",
            &[self.activity.into()],
        )?;
        self.env
            .call_method(&dialog, "requestWindowFeature", "(I)Z", &[1.into()])?;
        let root = self.column()?;
        self.background(&root, self.state.surface)?;
        self.pad(&root, 20, 16, 20, 20)?;
        if !title.is_empty() {
            let heading = self.text(title, 22.0)?;
            self.env
                .call_method(&heading, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
            self.pad(&heading, 4, 0, 4, 12)?;
            self.add(&root, &heading, MATCH, WRAP)?;
        }
        self.add(&root, content, MATCH, WRAP)?;
        self.env.call_method(
            &dialog,
            "setContentView",
            "(Landroid/view/View;)V",
            &[(&root).into()],
        )?;
        let window = self
            .env
            .call_method(&dialog, "getWindow", "()Landroid/view/Window;", &[])?
            .l()?;
        self.env
            .call_method(&window, "setGravity", "(I)V", &[81.into()])?;
        self.present(&dialog)?;
        self.env
            .call_method(
                &window,
                "setLayout",
                "(II)V",
                &[self.state.width.min(self.dp(640)).into(), WRAP.into()],
            )?
            .v()
    }

    fn drop_modal(&mut self, depth: usize) {
        self.state.bindings.clear(Group::Dialog(depth));
        self.state.bindings.clear(Group::Rows(depth));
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
        if self.state.dialogs.is_empty() && self.state.refresh_pending {
            self.refresh()?;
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
        self.state.refresh_pending = false;
        while let Some(dialog) = self.state.dialogs.last() {
            self.env.call_method(dialog, "dismiss", "()V", &[])?;
            self.pop_modal()?;
        }
        Ok(())
    }
}
