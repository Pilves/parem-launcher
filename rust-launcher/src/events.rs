//! Listeners carry an owner and an opaque number. A binding can never outlive
//! its screen, list update, or dialog. Late worker replies simply miss the map.
use crate::{Obj, Result, Ui};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JValue},
};
use std::{
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex},
};

#[derive(Clone, Debug)]
pub(crate) struct Touch {
    pub action: i32,
    pub raw_x: f32,
    pub raw_y: f32,
    pub time: i64,
}

impl Ui<'_, '_> {
    /// Only widget forwarding and batched letter strokes need local coordinates.
    pub fn motion_xy(&mut self) -> Result<(f32, f32)> {
        Ok((
            self.env
                .call_method(&self.motion, "getX", "()F", &[])?
                .f()?,
            self.env
                .call_method(&self.motion, "getY", "()F", &[])?
                .f()?,
        ))
    }

    pub(crate) fn touch(&mut self, action: i32) -> Result<Touch> {
        Ok(Touch {
            action,
            raw_x: self
                .env
                .call_method(&self.motion, "getRawX", "()F", &[])?
                .f()?,
            raw_y: self.motion_raw_y()?,
            time: self
                .env
                .call_method(&self.motion, "getEventTime", "()J", &[])?
                .j()?,
        })
    }

    pub(crate) fn motion_raw_y(&mut self) -> Result<f32> {
        self.env
            .call_method(&self.motion, "getRawY", "()F", &[])?
            .f()
    }
}

pub(super) enum Event {
    Action,
    Motion,
    Text(String),
    Item(i32),
}
type Handler = Rc<dyn Fn(&mut Ui, Event) -> Result<bool>>;
type Binder = Rc<dyn for<'a, 'j> Fn(&mut Ui<'a, 'j>, i32, Obj<'j>) -> Result<Obj<'j>>>;
pub(crate) type WorkerTask = Box<dyn FnOnce(&mut JNIEnv) + Send>;

fn action_handler(f: impl Fn(&mut Ui) -> Result + 'static) -> Handler {
    Rc::new(move |ui, _| {
        f(ui)?;
        Ok(true)
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Group {
    Activity,
    #[default]
    Screen,
    Rows(usize),
    Dialog(usize),
}
#[derive(Default)]
pub(super) struct Bindings {
    next: i32,
    current: Group,
    actions: HashMap<i32, (Group, Handler)>,
    adapters: HashMap<i32, (Group, Binder)>,
    // The Handler still has the Runnable even if its row or sheet went away.
    screen_posts: Vec<i32>,
}
impl Bindings {
    fn token(&mut self) -> i32 {
        self.next = self.next.wrapping_add(1);
        self.next
    }
    fn insert(&mut self, handler: Handler) -> i32 {
        let token = self.token();
        self.actions.insert(token, (self.current, handler));
        token
    }
    fn posted(&mut self, token: i32, handler: Handler) {
        if self.current != Group::Activity {
            self.screen_posts.push(token);
        }
        self.actions.insert(token, (self.current, handler));
    }
    fn take_post(&mut self, token: i32) -> Option<(Group, Handler)> {
        self.screen_posts.retain(|&t| t != token);
        self.actions.remove(&token)
    }
    fn clear(&mut self, group: Group) {
        // Clear a dialog and its rows in one pass. Replacing just the rows
        // leaves that dialog's edit fields and other listeners intact.
        let keep =
            |g: Group| g != group && !matches!(g, Group::Rows(d) if group == Group::Dialog(d));
        self.actions.retain(|_, (g, _)| keep(*g));
        self.adapters.retain(|_, (g, _)| keep(*g));
    }
    fn replace_rows(&mut self) -> Group {
        let depth = match self.current {
            Group::Dialog(depth) | Group::Rows(depth) => depth,
            _ => 0,
        };
        let group = Group::Rows(depth);
        self.clear(group);
        group
    }
    pub fn in_dialog(&self) -> bool {
        matches!(self.current, Group::Dialog(_) | Group::Rows(1..))
    }
    pub fn close_dialog(&mut self, depth: usize) {
        self.clear(Group::Dialog(depth));
        // A row may dismiss its own dialog and then post work. Keep that
        // work with the surviving parent instead of the next dialog.
        if matches!(self.current, Group::Dialog(n) | Group::Rows(n) if n == depth) {
            self.current = if depth > 1 {
                Group::Dialog(depth - 1)
            } else {
                Group::Screen
            };
        }
    }
    fn new_screen(&mut self) -> bool {
        self.actions.retain(|_, (g, _)| *g == Group::Activity);
        self.adapters.retain(|_, (g, _)| *g == Group::Activity);
        self.current = Group::Screen;
        let cancel = !self.screen_posts.is_empty();
        self.screen_posts.clear();
        cancel
    }
}

impl<'j> Ui<'_, 'j> {
    pub(super) fn new_screen(&mut self) {
        // Only our screen posts carry this token. Leave the activity's app
        // monitor, clock observer and worker deliveries on the same Handler.
        if self.state.bindings.new_screen()
            && let Some(handler) = &self.state.main_handler
            && self
                .env
                .call_method(
                    handler,
                    "removeCallbacksAndMessages",
                    "(Ljava/lang/Object;)V",
                    &[handler.as_obj().into()],
                )
                .is_err()
        {
            // Stale tokens will still miss the binding map.
            let _ = self.env.exception_clear();
        }
    }
    fn scoped<R>(&mut self, group: Group, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        let old = std::mem::replace(&mut self.state.bindings.current, group);
        let ret = f(self);
        self.state.bindings.current = old;
        ret
    }
    pub fn rows<R>(&mut self, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        let group = self.state.bindings.replace_rows();
        self.scoped(group, f)
    }
    pub fn modal<R>(&mut self, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        self.dismiss_all()?;
        self.child_modal(f)
    }
    pub fn child_modal<R>(&mut self, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        let depth = self.state.dialogs.len() + 1;
        self.state.bindings.clear(Group::Dialog(depth));
        let result = self.scoped(Group::Dialog(depth), f);
        if result.is_err() && self.state.dialogs.len() < depth {
            self.state.bindings.close_dialog(depth);
            self.state.on_dismiss.remove(&depth);
        }
        result
    }
    pub fn after_dismiss(&mut self, f: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        let depth = match self.state.bindings.current {
            Group::Dialog(depth) => depth,
            _ => self.state.dialogs.len(),
        };
        if depth == 0 {
            return Ok(());
        }
        // A settings row may add a refresh after a sheet has registered
        // its own cleanup. Preserve the cleanup and run it first.
        let prior = self.state.on_dismiss.remove(&depth);
        self.state.on_dismiss.insert(
            depth,
            Rc::new(move |ui| {
                if let Some(cleanup) = &prior {
                    cleanup(ui)?;
                }
                f(ui)
            }),
        );
        Ok(())
    }
    pub(crate) fn screen<R>(&mut self, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        self.scoped(Group::Screen, f)
    }
    pub fn persistent<R>(&mut self, f: impl FnOnce(&mut Self) -> Result<R>) -> Result<R> {
        self.scoped(Group::Activity, f)
    }
    pub(super) fn run_event(&mut self, token: i32, event: Event, once: bool) -> Result<bool> {
        let binding = if once {
            self.state.bindings.take_post(token)
        } else {
            self.state.bindings.actions.get(&token).cloned()
        };
        match binding {
            Some((group, handler)) => self.scoped(group, |ui| handler(ui, event)),
            None => Ok(false),
        }
    }
    pub(super) fn bind_view(
        &mut self,
        token: i32,
        position: i32,
        view: Obj<'j>,
    ) -> Result<Obj<'j>> {
        if let Some((group, binder)) = self.state.bindings.adapters.get(&token).cloned() {
            self.scoped(group, |ui| binder(ui, position, view))
        } else if view.is_null() {
            self.text("", 16.0)
        } else {
            Ok(view)
        }
    }
    pub fn update_adapter(&mut self, list: &Obj, count: i32) -> Result {
        let adapter = self
            .env
            .call_method(list, "getAdapter", "()Landroid/widget/ListAdapter;", &[])?
            .l()?;
        self.env.set_field(&adapter, "count", "I", count.into())?;
        self.env
            .call_method(&adapter, "notifyDataSetChanged", "()V", &[])?
            .v()?;
        self.env.delete_local_ref(adapter)
    }
    pub fn adapter(
        &mut self,
        list: &Obj,
        count: i32,
        bind: impl for<'b, 'k> Fn(&mut Ui<'b, 'k>, i32, Obj<'k>) -> Result<Obj<'k>> + 'static,
    ) -> Result {
        let bindings = &mut self.state.bindings;
        let token = bindings.token();
        bindings
            .adapters
            .insert(token, (bindings.current, Rc::new(bind)));
        let adapter = self.env.new_object(
            "com/parem/launcher/rust/Adapter",
            "(Landroid/app/Activity;II)V",
            &[self.activity.into(), token.into(), count.into()],
        )?;
        self.env
            .call_method(
                list,
                "setAdapter",
                "(Landroid/widget/ListAdapter;)V",
                &[(&adapter).into()],
            )?
            .v()?;
        self.env.delete_local_ref(adapter)
    }
    pub(super) fn listener(&mut self, token: i32) -> Result<Obj<'j>> {
        self.env.new_object(
            "com/parem/launcher/rust/Listener",
            "(Landroid/app/Activity;I)V",
            &[self.activity.into(), token.into()],
        )
    }
    // A screen or settings page can bind dozens of listeners in one callback.
    // Release each local once the view holds it.
    fn listen(&mut self, v: &Obj, method: &str, signature: &str, handler: Handler) -> Result {
        let token = self.state.bindings.insert(handler);
        let listener = self.listener(token)?;
        self.env
            .call_method(v, method, signature, &[(&listener).into()])?
            .v()?;
        self.env.delete_local_ref(listener)
    }
    pub fn on_layout(&mut self, v: &Obj, f: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        self.listen(
            v,
            "addOnLayoutChangeListener",
            "(Landroid/view/View$OnLayoutChangeListener;)V",
            action_handler(f),
        )
    }

    pub fn on_click(&mut self, v: &Obj, f: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        self.listen(
            v,
            "setOnClickListener",
            "(Landroid/view/View$OnClickListener;)V",
            action_handler(f),
        )
    }
    pub fn on_long(&mut self, v: &Obj, f: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        self.listen(
            v,
            "setOnLongClickListener",
            "(Landroid/view/View$OnLongClickListener;)V",
            action_handler(f),
        )
    }
    pub fn on_touch(
        &mut self,
        v: &Obj,
        f: impl Fn(&mut Ui, Touch) -> Result<bool> + 'static,
    ) -> Result {
        self.on_motion(v, move |ui, action| {
            let touch = ui.touch(action)?;
            f(ui, touch)
        })
    }
    /// Lists and widgets only read the coordinates they actually need.
    pub(crate) fn on_motion(
        &mut self,
        v: &Obj,
        f: impl Fn(&mut Ui, i32) -> Result<bool> + 'static,
    ) -> Result {
        self.listen(
            v,
            "setOnTouchListener",
            "(Landroid/view/View$OnTouchListener;)V",
            Rc::new(move |ui, e| {
                if let Event::Motion = e {
                    let action = ui
                        .env
                        .call_method(&ui.motion, "getActionMasked", "()I", &[])?
                        .i()?;
                    f(ui, action)
                } else {
                    Ok(false)
                }
            }),
        )
    }
    pub fn on_change(
        &mut self,
        v: &Obj,
        f: impl Fn(&mut Ui, String) -> Result + 'static,
    ) -> Result {
        self.listen(
            v,
            "addTextChangedListener",
            "(Landroid/text/TextWatcher;)V",
            Rc::new(move |ui, e| {
                if let Event::Text(s) = e {
                    f(ui, s)?;
                }
                Ok(true)
            }),
        )
    }
    pub fn on_edit(&mut self, v: &Obj, f: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        self.listen(
            v,
            "setOnEditorActionListener",
            "(Landroid/widget/TextView$OnEditorActionListener;)V",
            action_handler(f),
        )
    }
    pub fn on_item_click(
        &mut self,
        v: &Obj,
        f: impl Fn(&mut Ui, i32) -> Result + 'static,
    ) -> Result {
        self.listen(
            v,
            "setOnItemClickListener",
            "(Landroid/widget/AdapterView$OnItemClickListener;)V",
            Rc::new(move |ui, e| {
                if let Event::Item(i) = e {
                    f(ui, i)?;
                }
                Ok(true)
            }),
        )
    }
    pub fn on_item_long(
        &mut self,
        v: &Obj,
        f: impl Fn(&mut Ui, i32) -> Result + 'static,
    ) -> Result {
        self.listen(
            v,
            "setOnItemLongClickListener",
            "(Landroid/widget/AdapterView$OnItemLongClickListener;)V",
            Rc::new(move |ui, e| {
                if let Event::Item(i) = e {
                    f(ui, i)?;
                }
                Ok(true)
            }),
        )
    }
    pub(crate) fn handler(&mut self) -> Result<GlobalRef> {
        if let Some(handler) = &self.state.main_handler {
            return Ok(handler.clone());
        }
        let looper = self
            .env
            .call_static_method(
                "android/os/Looper",
                "getMainLooper",
                "()Landroid/os/Looper;",
                &[],
            )?
            .l()?;
        let handler = self.env.new_object(
            "android/os/Handler",
            "(Landroid/os/Looper;)V",
            &[(&looper).into()],
        )?;
        let handler = self.env.new_global_ref(handler)?;
        self.state.main_handler = Some(handler.clone());
        Ok(handler)
    }
    pub fn cancel_callbacks(&mut self) -> Result {
        if let Some(handler) = self.state.main_handler.take() {
            self.env.call_method(
                &handler,
                "removeCallbacksAndMessages",
                "(Ljava/lang/Object;)V",
                &[(&Obj::null()).into()],
            )?;
        }
        Ok(())
    }
    pub fn after(&mut self, ms: i64, f: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        self.post(ms, action_handler(f))
    }
    // The animation can finish inside another callback. Give it a one-shot
    // main-thread message so the new screen never re-enters a borrowed Ui.
    pub(super) fn keyboard_message(
        &mut self,
        listener: &Obj,
        f: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result {
        let token = self.state.bindings.token();
        let run = self.listener(token)?;
        let handler = self.handler()?;
        let message = self
            .env
            .call_static_method(
                "android/os/Message",
                "obtain",
                "(Landroid/os/Handler;Ljava/lang/Runnable;)Landroid/os/Message;",
                &[(&handler).into(), (&run).into()],
            )?
            .l()?;
        self.env.set_field(
            listener,
            "imeNext",
            "Landroid/os/Message;",
            (&message).into(),
        )?;
        self.state.bindings.posted(token, action_handler(f));
        Ok(())
    }

    fn post(&mut self, ms: i64, callback: Handler) -> Result {
        let token = self.state.bindings.token();
        let run = self.listener(token)?;
        let handler = self.handler()?;
        let untagged = Obj::null();
        let tag = if self.state.bindings.current == Group::Activity {
            JValue::Object(&untagged)
        } else {
            JValue::Object(handler.as_obj())
        };
        let posted = self
            .env
            .call_method(
                &handler,
                "postDelayed",
                "(Ljava/lang/Runnable;Ljava/lang/Object;J)Z",
                &[(&run).into(), tag, ms.into()],
            )?
            .z()?;
        if posted {
            // The main looper can only run the post after this callback returns.
            self.state.bindings.posted(token, callback);
        }
        self.env.delete_local_ref(run)
    }

    /// The worker only receives the application Context. View and preference
    /// updates run back on the owning main thread if its token is still live.
    pub fn background_work<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&mut JNIEnv, &Obj) -> Result<T> + Send + 'static,
        finish: impl Fn(&mut Ui, T) -> Result + 'static,
    ) -> Result {
        self.dispatch_work(work, finish, |vm, task| {
            std::thread::Builder::new()
                .name("Parem work".into())
                .spawn(move || {
                    if let Ok(mut env) = vm.attach_current_thread() {
                        task(&mut env);
                    }
                })
                .map(|_| ())
        })
    }

    fn application_context(&mut self) -> Result<GlobalRef> {
        if let Some(context) = &self.state.application_context {
            return Ok(context.clone());
        }
        let context = self
            .env
            .call_method(
                self.activity,
                "getApplicationContext",
                "()Landroid/content/Context;",
                &[],
            )?
            .l()?;
        let context = self.env.new_global_ref(context)?;
        self.state.application_context = Some(context.clone());
        Ok(context)
    }

    /// Alternate schedulers share the same weak, screen-scoped delivery.
    /// A reused thread must give each task a fresh JNI local frame.
    pub(crate) fn dispatch_work<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&mut JNIEnv, &Obj) -> Result<T> + Send + 'static,
        finish: impl Fn(&mut Ui, T) -> Result + 'static,
        schedule: impl FnOnce(jni::JavaVM, WorkerTask) -> std::io::Result<()>,
    ) -> Result {
        let vm = self.env.get_java_vm()?;
        let context = self.application_context()?;
        let handler = self.handler()?;
        let token = self.state.bindings.token();
        let listener = self.listener(token)?;
        // Only the binding owns the Activity reference. A long-running
        // download must not hold its former Activity after it is destroyed.
        let data = Arc::new((self.env.new_global_ref(&listener)?, Mutex::new(None::<T>)));
        self.env.delete_local_ref(listener)?;
        let destination = Arc::downgrade(&data);
        let group = self.state.bindings.current;
        let callback: Handler = Rc::new(move |ui, _| {
            let value = data.1.lock().ok().and_then(|mut slot| slot.take());
            if let Some(value) = value {
                finish(ui, value)?;
            }
            Ok(true)
        });
        self.state.bindings.actions.insert(token, (group, callback));
        let task = Box::new(move |env: &mut JNIEnv| {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                work(env, context.as_obj())
            }));
            let answer = match result {
                Ok(Ok(value)) => Some(value),
                Ok(Err(err)) => {
                    crate::bridge::report(env, "background", Some(&err));
                    None
                }
                Err(_) => {
                    crate::bridge::report(env, "background", None);
                    None
                }
            };
            let Some(target) = destination.upgrade() else {
                return;
            };
            let (listener, output) = &*target;
            if let Ok(mut slot) = output.lock() {
                *slot = answer;
            }
            if let Err(err) = env.call_method(
                &handler,
                "post",
                "(Ljava/lang/Runnable;)Z",
                &[JValue::Object(listener.as_obj())],
            ) {
                crate::bridge::report(env, "return to main thread", Some(&err));
            }
        });
        if schedule(vm, task).is_err() {
            self.state.bindings.actions.remove(&token);
            return Err(jni::errors::Error::NullPtr("worker thread"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_focus_windows_drops_old_handlers_and_closing_releases_the_draft() {
        let mut b = Bindings::default();
        let page = b.insert(action_handler(|_| Ok(())));
        b.current = b.replace_rows();
        let page_row = b.insert(action_handler(|_| Ok(())));
        for _ in 0..3 {
            b.current = Group::Dialog(1);
            let toggle = b.insert(action_handler(|_| Ok(())));
            let draft = Rc::new(std::cell::Cell::new(false));
            for count in [3, 2, 0, 1] {
                // A long press can replace its own row group.
                b.current = b.replace_rows();
                assert_eq!(b.current, Group::Rows(1));
                assert_eq!(Rc::strong_count(&draft), 1);
                for _ in 0..2 * count {
                    let d = draft.clone();
                    b.insert(action_handler(move |_| {
                        d.set(true);
                        Ok(())
                    }));
                }
                assert_eq!(Rc::strong_count(&draft), 1 + 2 * count);
                assert!(b.actions.contains_key(&toggle));
            }
            b.close_dialog(1);
            assert_eq!(Rc::strong_count(&draft), 1);
            assert_eq!(b.actions.len(), 2);
            assert!(b.actions.contains_key(&page) && b.actions.contains_key(&page_row));
        }
    }

    #[test]
    fn pause_ticks_and_ready_button_belong_to_the_child_until_it_closes() {
        let mut b = Bindings {
            current: Group::Dialog(1),
            ..Default::default()
        };
        let parent = b.insert(action_handler(|_| Ok(())));
        // The first post starts the clock. Five seconds later the button
        // becomes clickable, unless the sheet closed before a tick ran.
        for dismiss_at in 0..=6 {
            b.current = Group::Dialog(2);
            for second in 0..=5 {
                let tick = b.token();
                b.posted(tick, action_handler(|_| Ok(())));
                if second == dismiss_at {
                    b.close_dialog(2);
                    assert!(b.take_post(tick).is_none());
                    break;
                }
                let (owner, _) = b.take_post(tick).unwrap();
                assert_eq!(owner, Group::Dialog(2));
                b.current = owner;
            }
            if dismiss_at == 6 {
                let ready = b.insert(action_handler(|_| Ok(())));
                assert!(b.actions.contains_key(&ready));
                b.close_dialog(2);
                assert!(!b.actions.contains_key(&ready));
            }
            assert_eq!(b.actions.len(), 1);
            assert!(b.actions.contains_key(&parent));
            assert!(b.screen_posts.is_empty());
        }
    }

    #[test]
    fn replace_screen_cancels_only_its_outstanding_posts() {
        let mut b = Bindings::default();
        let post = |b: &mut Bindings, group| {
            b.current = group;
            let token = b.token();
            b.posted(token, Rc::new(|_, _| Ok(true)));
            token
        };
        let monitor = post(&mut b, Group::Activity);
        let layout = post(&mut b, Group::Screen);
        assert!(b.take_post(layout).is_some());
        assert!(!b.new_screen());
        let hold = post(&mut b, Group::Screen);
        let parent = post(&mut b, Group::Dialog(1));
        let child = post(&mut b, Group::Rows(2));
        b.close_dialog(2);
        assert!(b.take_post(parent).is_some());
        assert_eq!(b.screen_posts, [hold, child]);
        assert!(b.new_screen());
        assert!(!b.new_screen());
        assert!(b.take_post(child).is_none());
        assert!(b.take_post(hold).is_none());
        assert!(b.take_post(monitor).is_some());
        assert!(b.take_post(monitor).is_none());
    }

    #[test]
    fn closing_a_child_sheet_keeps_follow_up_callbacks_with_the_parent() {
        let mut b = Bindings::default();
        let cb: Handler = Rc::new(|_, _| Ok(true));
        b.current = Group::Rows(2);
        let gone = b.insert(cb.clone());
        b.close_dialog(2);
        assert!(b.in_dialog());
        assert_eq!(b.current, Group::Dialog(1));
        assert!(!b.actions.contains_key(&gone));
        // Add another app closes the checklist, adds a parent row and
        // immediately opens a limit picker at the old checklist's depth.
        let next = b.insert(cb.clone());
        b.current = Group::Dialog(2);
        let choice = b.insert(cb.clone());
        b.close_dialog(2);
        assert!(!b.actions.contains_key(&choice));
        assert!(b.actions.contains_key(&next));
        b.close_dialog(1);
        assert!(!b.actions.contains_key(&next));
        assert_eq!(b.current, Group::Screen);
        let follow = b.insert(cb);
        b.close_dialog(1);
        assert!(b.actions.contains_key(&follow));
    }
    #[test]
    fn new_screen_drops_handlers_and_preserves_pending_app_query() {
        let mut b = Bindings::default();
        let cb: Handler = Rc::new(|_, _| Ok(true));
        b.current = Group::Activity;
        let keep = b.insert(cb.clone());
        for g in [Group::Dialog(1), Group::Screen, Group::Rows(0)] {
            b.current = g;
            b.insert(cb.clone());
        }
        b.clear(Group::Rows(0));
        assert_eq!(b.actions.len(), 3);
        b.new_screen();
        assert_eq!(b.actions.len(), 1);
        assert!(b.actions.contains_key(&keep));
        assert_ne!(b.insert(cb), keep);
    }
}
