//! Bottom sheets: the one way this app shows a menu, a choice or a short form.
//! Rows are the platform's own Button, CheckBox and RadioButton without their
//! look, so TalkBack gets the role and the state from the widget itself.
mod checklist;
mod drag;

pub(crate) use checklist::Checklist;

use crate::{MATCH, Obj, Result, Ui, WRAP};
use drag::{Drag, Pull};
use jni::{JNIEnv, objects::JValue, strings::JNIString};
use std::{cell::RefCell, rc::Rc};

type Action = Rc<dyn Fn(&mut Ui) -> Result>;

pub(crate) const ROOT: i32 = 9000;
const SCROLL: i32 = 9001;
const TIME: i32 = 9003;

const SIDE: i32 = 24;
const CHECKED: i32 = 0x0101_00a0;
const PRESSED: i32 = 0x0101_00a7;
const FOCUSED: i32 = 0x0101_009c;
/// Vertically centred, at the start of the line.
const MIDDLE_START: i32 = 0x0080_0013;
/// How far the scroller keeps its rows below the rounded corners.
const TOP: i32 = 12;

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
    /// A check box flips and an available radio button turns on before the action runs. Read it
    /// with `ui.is_checked`, and turn the rest of a radio group off with `ui.set_checked`.
    pub(crate) fn keep_open(mut self) -> Self {
        self.keep_open = true;
        self
    }
    /// Android flips a CompoundButton before dispatching its click. A dimmed choice can
    /// explain why it is unavailable (for example a Home layout that would hide apps).
    fn check_to_restore(&self) -> Option<bool> {
        match self.check? {
            Check::Choice(on) if self.dimmed => Some(on),
            Check::Box(on) | Check::Choice(on) if !self.keep_open => Some(on),
            _ => None,
        }
    }
    fn description(&self) -> String {
        self.summary.as_ref().map_or_else(
            || self.text.clone(),
            |hint| format!("{}, {hint}", self.text),
        )
    }
}

pub(crate) struct Sheet<'j> {
    column: Obj<'j>,
    submenu: bool,
    on_dismiss: Option<Action>,
    drag: Rc<RefCell<Drag>>,
    slop: f32,
}

fn call(ui: &mut Ui, v: &Obj, name: &str, sig: &str, args: &[JValue]) -> Result {
    ui.env.call_method(v, name, sig, args).map(drop)
}

fn get<'j>(
    ui: &mut Ui<'_, 'j>,
    v: &Obj,
    name: impl Into<JNIString>,
    sig: &str,
    args: &[JValue],
) -> Result<Obj<'j>> {
    ui.env.call_method(v, name, sig, args)?.l()
}

fn resource(ui: &mut Ui, name: &str, kind: &str) -> Result<i32> {
    let res = get(
        ui,
        ui.activity,
        "getResources",
        "()Landroid/content/res/Resources;",
        &[],
    )?;
    let name = ui.js(name)?;
    let kind = ui.js(kind)?;
    let package = ui.js(&ui.state.package)?;
    ui.env
        .call_method(
            &res,
            "getIdentifier",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[(&name).into(), (&kind).into(), (&package).into()],
        )?
        .i()
}

fn configuration(env: &mut JNIEnv, context: &Obj, field: &str) -> Result<i32> {
    let res = env
        .call_method(
            context,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let config = env
        .call_method(
            &res,
            "getConfiguration",
            "()Landroid/content/res/Configuration;",
            &[],
        )?
        .l()?;
    env.get_field(&config, field, "I")?.i()
}

struct Tints {
    outline: i32,
    on_accent: i32,
    destructive: i32,
    ripple: i32,
}

fn tints(ui: &Ui) -> Tints {
    let (outline, on_accent, destructive, ripple): (u32, u32, u32, u32) =
        match (ui.state.eink, ui.state.dark) {
            (true, _) => (
                ui.state.fg as u32,
                ui.state.surface as u32,
                ui.state.fg as u32,
                0,
            ),
            (_, true) => (0xff7d_786e, 0xff00_3c30, 0xffff_b09f, 0x1f8e_d3bd),
            (_, false) => (0xff85_7f74, 0xffff_ffff, 0xff9e_2f1f, 0x1f1e_6b59),
        };
    Tints {
        outline: outline as i32,
        on_accent: on_accent as i32,
        destructive: destructive as i32,
        ripple: ripple as i32,
    }
}

fn shape<'j>(ui: &mut Ui<'_, 'j>, fill: i32, radius: i32) -> Result<Obj<'j>> {
    let shape = ui
        .env
        .new_object("android/graphics/drawable/GradientDrawable", "()V", &[])?;
    call(ui, &shape, "setColor", "(I)V", &[fill.into()])?;
    if radius > 0 {
        let radius = ui.dp(radius) as f32;
        call(ui, &shape, "setCornerRadius", "(F)V", &[radius.into()])?;
    }
    Ok(shape)
}

fn add_state(ui: &mut Ui, states: &Obj, when: i32, drawable: &Obj) -> Result {
    let set = ui.env.new_int_array(1)?;
    ui.env.set_int_array_region(&set, 0, &[when])?;
    call(
        ui,
        states,
        "addState",
        "([ILandroid/graphics/drawable/Drawable;)V",
        &[(&set).into(), drawable.into()],
    )
}

/// Touch feedback: a ripple, or on e-ink an outline while pressed or focused.
fn feedback<'j>(ui: &mut Ui<'_, 'j>, fill: Option<i32>) -> Result<Obj<'j>> {
    if ui.state.eink {
        let states =
            ui.env
                .new_object("android/graphics/drawable/StateListDrawable", "()V", &[])?;
        let outlined = shape(ui, ui.state.surface, 8)?;
        let args = [ui.dp(1).into(), ui.state.fg.into()];
        call(ui, &outlined, "setStroke", "(II)V", &args)?;
        add_state(ui, &states, PRESSED, &outlined)?;
        add_state(ui, &states, FOCUSED, &outlined)?;
        return Ok(states);
    }
    let tints = tints(ui);
    let (ripple, content, mask) = match fill {
        Some(fill) => {
            let ripple = (tints.on_accent & 0x00ff_ffff) | 0x3300_0000;
            (ripple, shape(ui, fill, 8)?, Obj::null())
        }
        None => {
            // A plain ripple needs only an opaque rectangular mask.
            let mask = ui.env.new_object(
                "android/graphics/drawable/ColorDrawable",
                "(I)V",
                &[(-1).into()],
            )?;
            (tints.ripple, Obj::null(), mask)
        }
    };
    let ripple = ui
        .env
        .call_static_method(
            "android/content/res/ColorStateList",
            "valueOf",
            "(I)Landroid/content/res/ColorStateList;",
            &[ripple.into()],
        )?
        .l()?;
    ui.env.new_object(
        "android/graphics/drawable/RippleDrawable",
        "(Landroid/content/res/ColorStateList;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;)V",
        &[(&ripple).into(), (&content).into(), (&mask).into()],
    )
}

fn set_drawable(ui: &mut Ui, v: &Obj, method: &str, drawable: &Obj) -> Result {
    call(
        ui,
        v,
        method,
        "(Landroid/graphics/drawable/Drawable;)V",
        &[drawable.into()],
    )
}

/// A text widget without the platform's look. Its class is what TalkBack speaks as the role.
fn widget<'j>(ui: &mut Ui<'_, 'j>, class: &str, text: &str, sp: f32) -> Result<Obj<'j>> {
    let view = ui.env.new_object(
        class,
        "(Landroid/content/Context;Landroid/util/AttributeSet;II)V",
        &[
            ui.activity.into(),
            (&Obj::null()).into(),
            0.into(),
            0.into(),
        ],
    )?;
    ui.apply_type(&view, sp)?;
    ui.set_text(&view, text)?;
    ui.gravity(&view, MIDDLE_START)?;
    let height = ui.dp(48).into();
    call(ui, &view, "setMinimumHeight", "(I)V", &[height])?;
    Ok(view)
}

/// A check box or radio button with its tick at the end of the line.
fn check_widget<'j>(ui: &mut Ui<'_, 'j>, check: Check, text: &str) -> Result<Obj<'j>> {
    let (class, on) = match check {
        Check::Box(on) => ("android/widget/CheckBox", on),
        Check::Choice(on) => ("android/widget/RadioButton", on),
    };
    let size = body(ui);
    let view = widget(ui, class, text, size)?;
    let id = resource(ui, "sheet_rust_check", "drawable")?;
    let tick = get(
        ui,
        ui.activity,
        "getDrawable",
        "(I)Landroid/graphics/drawable/Drawable;",
        &[id.into()],
    )?;
    let accent = ui.state.accent.into();
    call(ui, &tick, "setTint", "(I)V", &[accent])?;
    let states = ui
        .env
        .new_object("android/graphics/drawable/StateListDrawable", "()V", &[])?;
    add_state(ui, &states, CHECKED, &tick)?;
    let size = ui.dp(24).into();
    call(
        ui,
        &states,
        "setBounds",
        "(IIII)V",
        &[0.into(), 0.into(), size, size],
    )?;
    let none = Obj::null();
    call(
        ui,
        &view,
        "setCompoundDrawablesRelative",
        "(Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;Landroid/graphics/drawable/Drawable;)V",
        &[
            (&none).into(),
            (&none).into(),
            (&states).into(),
            (&none).into(),
        ],
    )?;
    let gap = ui.dp(8).into();
    call(ui, &view, "setCompoundDrawablePadding", "(I)V", &[gap])?;
    call(ui, &view, "setChecked", "(Z)V", &[on.into()])?;
    if let Check::Box(on) = check {
        speak_state(ui, &view, on)?;
    }
    Ok(view)
}

fn speak_state(ui: &mut Ui, view: &Obj, on: bool) -> Result {
    if ui.state.sdk < 30 {
        return Ok(());
    }
    let state = ui.s(if on { "on" } else { "off" });
    let state = ui.js(&state)?;
    call(
        ui,
        view,
        "setStateDescription",
        "(Ljava/lang/CharSequence;)V",
        &[(&state).into()],
    )
}

fn body(ui: &Ui) -> f32 {
    if ui.state.tablet { 20. } else { 18. }
}

fn span(ui: &mut Ui, text: &Obj, span: &Obj, from: usize, to: usize) -> Result {
    let args = [
        span.into(),
        (from as i32).into(),
        (to as i32).into(),
        0x21.into(),
    ];
    call(ui, text, "setSpan", "(Ljava/lang/Object;III)V", &args)
}

/// Label, a 4dp line and the summary in one text, so that a row stays one widget.
pub(crate) fn set_summary(ui: &mut Ui, view: &Obj, label: &str, summary: &str) -> Result {
    let units = |text: &str| text.encode_utf16().count();
    let gap = units(label) + 1;
    let (start, end) = (gap + 1, gap + 1 + units(summary));
    let body = body(ui);
    let size = ui.env.call_method(view, "getTextSize", "()F", &[])?.f()?;
    let joined = ui.js(&format!("{label}\n\n{summary}"))?;
    let text = ui.env.new_object(
        "android/text/SpannableString",
        "(Ljava/lang/CharSequence;)V",
        &[(&joined).into()],
    )?;
    let line = |sp: f32| ((size * sp / body).round() as i32).max(1);
    for (height, from, to) in [
        (line(24.), 0, gap),
        (ui.dp(4).max(1), gap, start),
        (line(20.), start, end),
    ] {
        let height = ui.env.new_object(
            "android/text/style/LineHeightSpan$Standard",
            "(I)V",
            &[height.into()],
        )?;
        span(ui, &text, &height, from, to)?;
    }
    for (scale, from, to) in [(0.1, gap, start), (14. / body, start, end)] {
        let scale = ui.env.new_object(
            "android/text/style/RelativeSizeSpan",
            "(F)V",
            &[scale.into()],
        )?;
        span(ui, &text, &scale, from, to)?;
    }
    let muted = ui.env.new_object(
        "android/text/style/ForegroundColorSpan",
        "(I)V",
        &[ui.state.muted.into()],
    )?;
    span(ui, &text, &muted, start, end)?;
    call(
        ui,
        view,
        "setText",
        "(Ljava/lang/CharSequence;)V",
        &[(&text).into()],
    )
}

fn margins<'j>(
    ui: &mut Ui<'_, 'j>,
    (width, height): (i32, i32),
    [left, top, right, bottom]: [i32; 4],
) -> Result<Obj<'j>> {
    let params = ui.env.new_object(
        "android/widget/LinearLayout$LayoutParams",
        "(II)V",
        &[width.into(), height.into()],
    )?;
    let edges = [left, top, right, bottom].map(|edge| ui.dp(edge).into());
    call(ui, &params, "setMargins", "(IIII)V", &edges)?;
    Ok(params)
}

/// Three rows of a list at the current text size. A keyboard can leave less
/// than that, and then the whole sheet scrolls instead of the list shrinking.
fn list_height(ui: &Ui) -> i32 {
    let line = body(ui) * 1.2 * ui.state.scale * ui.state.system_scale;
    ui.dp((3. * (28. + line).max(48.)) as i32)
}

/// START follows the direction of each text, so an untranslated label would
/// sit on the wrong side of a right-to-left page. VIEW_START follows the page.
pub(crate) fn align_start(ui: &mut Ui, view: &Obj) -> Result {
    const VIEW_START: i32 = 5;
    call(ui, view, "setTextAlignment", "(I)V", &[VIEW_START.into()])
}

fn heading(ui: &mut Ui, view: &Obj) -> Result {
    call(ui, view, "setAccessibilityHeading", "(Z)V", &[true.into()])
}

fn add_with(ui: &mut Ui, parent: &Obj, child: &Obj, params: &Obj) -> Result {
    call(
        ui,
        parent,
        "addView",
        "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[child.into(), params.into()],
    )
}

/// IMPORTANT_FOR_ACCESSIBILITY_NO: the view itself is skipped, its children are not.
fn unspoken(ui: &mut Ui, view: &Obj) -> Result {
    call(
        ui,
        view,
        "setImportantForAccessibility",
        "(I)V",
        &[2.into()],
    )
}

// Once the sheet takes over a drag, the scroller will never receive UP.
// Cancel its stretch using a copy of the event Android lent us. Calling
// onTouchEvent directly avoids dispatching back through our listener.
fn cancel_scroll(ui: &mut Ui, scroll: &Obj) -> Result {
    if !ui.env.is_same_object(&ui.motion_view, scroll)? {
        return Ok(());
    }
    let cancel = ui
        .env
        .call_static_method(
            "android/view/MotionEvent",
            "obtainNoHistory",
            "(Landroid/view/MotionEvent;)Landroid/view/MotionEvent;",
            &[(&ui.motion).into()],
        )?
        .l()?;
    const ACTION_CANCEL: i32 = 3;
    call(ui, &cancel, "setAction", "(I)V", &[ACTION_CANCEL.into()])?;
    call(
        ui,
        scroll,
        "onTouchEvent",
        "(Landroid/view/MotionEvent;)Z",
        &[(&cancel).into()],
    )?;
    call(ui, &cancel, "recycle", "()V", &[])
}

impl<'j> Sheet<'j> {
    fn new(ui: &mut Ui<'_, 'j>) -> Result<Self> {
        let column = ui.column()?;
        ui.pad(&column, 0, 0, 0, SIDE)?;
        let handle = ui.view("android/view/View")?;
        let bar = shape(ui, tints(ui).outline, 2)?;
        set_drawable(ui, &handle, "setBackground", &bar)?;
        unspoken(ui, &handle)?;
        let size = (ui.dp(32), ui.dp(4));
        let params = margins(ui, size, [0, 0, 0, 16])?;
        ui.env.set_field(&params, "gravity", "I", 1.into())?;
        add_with(ui, &column, &handle, &params)?;
        let config = ui
            .env
            .call_static_method(
                "android/view/ViewConfiguration",
                "get",
                "(Landroid/content/Context;)Landroid/view/ViewConfiguration;",
                &[ui.activity.into()],
            )?
            .l()?;
        let slop = ui
            .env
            .call_method(&config, "getScaledTouchSlop", "()I", &[])?
            .i()? as f32;
        Ok(Self {
            column,
            submenu: false,
            on_dismiss: None,
            drag: Rc::default(),
            slop,
        })
    }

    /// Give an inner list a few rows at least and all spare height in a full sheet.
    pub(crate) fn weighted(&mut self, ui: &mut Ui<'_, 'j>, list: &Obj) -> Result {
        ui.weight(&self.column, list, MATCH, list_height(ui), 1.)
    }
    pub(crate) fn pane_name(&self, ui: &mut Ui, title: &str) -> Result {
        let text = ui.js(title)?;
        call(
            ui,
            &self.column,
            "setAccessibilityPaneTitle",
            "(Ljava/lang/CharSequence;)V",
            &[(&text).into()],
        )
    }

    pub(crate) fn title(&mut self, ui: &mut Ui<'_, 'j>, text: &str) -> Result {
        let size = if ui.state.tablet { 32. } else { 28. };
        let title = ui.text(text, size)?;
        align_start(ui, &title)?;
        heading(ui, &title)?;
        ui.pad(&title, SIDE, 8, SIDE, 8)?;
        self.view(ui, &title)
    }
    pub(crate) fn message(&mut self, ui: &mut Ui<'_, 'j>, text: &str) -> Result {
        let size = body(ui);
        let message = ui.text(text, size)?;
        align_start(ui, &message)?;
        ui.pad(&message, SIDE, 8, SIDE, 16)?;
        self.view(ui, &message)
    }
    /// A gap and a caption that heads the rows below it.
    pub(crate) fn section(&mut self, ui: &mut Ui<'_, 'j>, text: &str) -> Result {
        self.gap(ui)?;
        let caption = ui.text(text, 14.)?;
        align_start(ui, &caption)?;
        ui.color(&caption, ui.state.muted)?;
        ui.pad(&caption, SIDE, 0, SIDE, 8)?;
        heading(ui, &caption)?;
        self.view(ui, &caption)
    }
    pub(crate) fn gap(&mut self, ui: &mut Ui<'_, 'j>) -> Result {
        let gap = ui.view("android/view/View")?;
        unspoken(ui, &gap)?;
        let height = if ui.state.tablet { 32 } else { 24 };
        let height = ui.dp(height);
        ui.add(&self.column, &gap, MATCH, height)
    }
    pub(crate) fn view(&mut self, ui: &mut Ui<'_, 'j>, view: &Obj) -> Result {
        ui.add(&self.column, view, MATCH, WRAP)
    }
    /// A text field. Android already insets its text and its line by 4dp.
    pub(crate) fn field(&mut self, ui: &mut Ui<'_, 'j>, field: &Obj) -> Result {
        let params = margins(ui, (MATCH, WRAP), [SIDE - 4, 0, SIDE - 4, 0])?;
        add_with(ui, &self.column, field, &params)
    }

    pub(crate) fn row(
        &mut self,
        ui: &mut Ui<'_, 'j>,
        row: Row,
        action: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result<Obj<'j>> {
        let body = body(ui);
        let view = match row.check {
            Some(check) => check_widget(ui, check, &row.text)?,
            None => {
                let size = if row.primary { 16. } else { body };
                widget(ui, "android/widget/Button", &row.text, size)?
            }
        };
        let filled = row.primary && !ui.state.eink;
        // widget already applied the standard foreground.
        if filled {
            ui.color(&view, tints(ui).on_accent)?;
        } else if row.destructive {
            ui.color(&view, tints(ui).destructive)?;
        } else if row.dimmed {
            ui.color(&view, ui.state.muted)?;
        }
        match &row.summary {
            Some(summary) => set_summary(ui, &view, &row.text, summary)?,
            None if !row.primary => {
                let size = ui.env.call_method(&view, "getTextSize", "()F", &[])?.f()?;
                let line = (size * 24. / body).round() as i32;
                call(ui, &view, "setLineHeight", "(I)V", &[line.into()])?;
            }
            None => {}
        }
        ui.describe(&view, &row.description())?;
        align_start(ui, &view)?;
        ui.pad(&view, SIDE, 14, SIDE, 14)?;
        let effect = feedback(ui, filled.then_some(ui.state.accent))?;
        set_drawable(ui, &view, "setBackground", &effect)?;
        self.bind(ui, &view, &row, Rc::new(action))?;
        self.draggable(ui, &view)?;
        if row.primary {
            let params = margins(ui, (MATCH, WRAP), [SIDE, 16, SIDE, 0])?;
            add_with(ui, &self.column, &view, &params)?;
        } else {
            ui.add(&self.column, &view, MATCH, WRAP)?;
        }
        Ok(view)
    }

    fn bind(&self, ui: &mut Ui<'_, 'j>, view: &Obj, row: &Row, action: Action) -> Result {
        let submenu = self.submenu;
        let keep_open = row.keep_open;
        let restore = row.check_to_restore();
        let checked = if restore.is_some() || matches!(row.check, Some(Check::Box(_))) {
            Some(ui.env.new_global_ref(view)?)
        } else {
            None
        };
        ui.on_click(view, move |ui| {
            if let Some(view) = &checked {
                if let Some(on) = restore {
                    call(ui, view, "setChecked", "(Z)V", &[on.into()])?;
                } else {
                    let on = ui.is_checked(view)?;
                    speak_state(ui, view, on)?;
                }
            }
            if keep_open {
                return action(ui);
            }
            // A sheet tells "cancelled" from "chosen" in its dismiss callback, so the
            // action has to run before it.
            let depth = ui.state.dialogs.len();
            let closed = ui.state.on_dismiss.remove(&depth);
            ui.dismiss()?;
            if submenu {
                ui.dismiss_all()?;
            }
            let result = action(ui);
            if let Some(closed) = closed {
                closed(ui)?;
            }
            result
        })
    }

    fn scroll_view(&self, ui: &mut Ui<'_, 'j>, fill: bool) -> Result<Obj<'j>> {
        let scroll = ui.scroll(&self.column)?;
        ui.set_id(&scroll, SCROLL)?;
        // Keep the rounded background in place while the rows scroll.
        let surface = shape(ui, ui.state.surface, 0)?;
        let corner = ui.dp(16) as f32;
        let corners = ui.env.new_float_array(8)?;
        let radii = [corner, corner, corner, corner, 0., 0., 0., 0.];
        ui.env.set_float_array_region(&corners, 0, &radii)?;
        call(
            ui,
            &surface,
            "setCornerRadii",
            "([F)V",
            &[(&corners).into()],
        )?;
        set_drawable(ui, &scroll, "setBackground", &surface)?;

        // Android fades the scrollbar even when all the rows fit.
        // A steady thumb only appears when there is more to scroll.
        let width = ui.dp(2);
        call(ui, &scroll, "setScrollBarSize", "(I)V", &[width.into()])?;
        call(
            ui,
            &scroll,
            "setScrollbarFadingEnabled",
            "(Z)V",
            &[false.into()],
        )?;
        call(ui, &scroll, "setFillViewport", "(Z)V", &[fill.into()])?;
        // With a keyboard the scroller can hold the focus before a row does.
        // Lighting up the whole sheet would point at nothing.
        call(
            ui,
            &scroll,
            "setDefaultFocusHighlightEnabled",
            "(Z)V",
            &[false.into()],
        )?;
        self.draggable(ui, &scroll)?;
        Ok(scroll)
    }

    fn draggable(&self, ui: &mut Ui<'_, 'j>, view: &Obj) -> Result {
        let slop = self.slop;
        let drag = Rc::clone(&self.drag);
        ui.on_touch(view, move |ui, touch| {
            let scroll = ui.find(SCROLL)?;
            if scroll.is_null() {
                return Ok(false);
            }
            let at_top = drag.borrow().needs_top(&touch)
                && !ui
                    .env
                    .call_method(&scroll, "canScrollVertically", "(I)Z", &[(-1).into()])?
                    .z()?;
            let height = if drag.borrow().needs_height(&touch) {
                ui.env.call_method(&scroll, "getHeight", "()I", &[])?.i()? as f32
            } else {
                0.
            };
            let pull = drag.borrow_mut().step(&touch, at_top, slop, height);
            match pull {
                Pull::Pass => return Ok(false),
                Pull::Start => {
                    cancel_scroll(ui, &scroll)?;
                    // Both calls reach every row: the pressed one must not click or stay lit.
                    call(ui, &scroll, "cancelLongPress", "()V", &[])?;
                    call(ui, &scroll, "setPressed", "(Z)V", &[false.into()])?;
                }
                Pull::Move(by) => call(ui, &scroll, "setTranslationY", "(F)V", &[by.into()])?,
                Pull::Settle if ui.still()? => {
                    call(ui, &scroll, "setTranslationY", "(F)V", &[0f32.into()])?
                }
                Pull::Settle => ui.settle_y(&scroll)?,
                Pull::Close => ui.dismiss()?,
            }
            Ok(true)
        })
    }

    /// Runs however the sheet closes: a row, Back, a tap outside or a drag. After a row it
    /// runs last, so the row's action can leave a mark that the sheet was not cancelled.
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
        self.modal(|ui| ui.raise(false, build))
    }
    /// Shows a sheet over the open one. Closing it returns there.
    pub(crate) fn child_sheet(
        &mut self,
        build: impl FnOnce(&mut Self, &mut Sheet<'j>) -> Result,
    ) -> Result {
        self.child_modal(|ui| ui.raise(false, build))
    }

    /// Back restores the menu that opened this branch. A final choice
    /// dismisses the entire menu before handing off to another feature.
    pub(crate) fn submenu(
        &mut self,
        build: impl FnOnce(&mut Self, &mut Sheet<'j>) -> Result,
    ) -> Result {
        self.child_sheet(|ui, sheet| {
            sheet.submenu = true;
            build(ui, sheet)
        })
    }

    /// One adjustable value. Android supplies touch, keyboard and accessibility
    /// stepping. Only the explicit commit button writes a new value.
    pub(crate) fn steps(
        &mut self,
        title: &str,
        labels: &[String],
        current: usize,
        commit: &str,
        pick: impl Fn(&mut Ui, usize) -> Result + 'static,
    ) -> Result {
        self.steps_with_note(title, None, labels, current, commit, pick)
    }

    pub(crate) fn steps_with_note(
        &mut self,
        title: &str,
        note: Option<&str>,
        labels: &[String],
        current: usize,
        commit: &str,
        pick: impl Fn(&mut Ui, usize) -> Result + 'static,
    ) -> Result {
        if labels.is_empty() {
            return Ok(());
        }
        self.child_sheet(|ui, sheet| {
            sheet.title(ui, title)?;
            if let Some(note) = note {
                sheet.message(ui, note)?;
            }
            let wheel = ui.view("android/widget/NumberPicker")?;
            let values =
                ui.env
                    .new_object_array(labels.len() as i32, "java/lang/String", Obj::null())?;
            for (i, label) in labels.iter().enumerate() {
                let text = ui.js(label)?;
                ui.env.set_object_array_element(&values, i as i32, &text)?;
            }
            call(
                ui,
                &wheel,
                "setMaxValue",
                "(I)V",
                &[((labels.len() - 1) as i32).into()],
            )?;
            call(
                ui,
                &wheel,
                "setDisplayedValues",
                "([Ljava/lang/String;)V",
                &[(&values).into()],
            )?;
            call(ui, &wheel, "setWrapSelectorWheel", "(Z)V", &[false.into()])?;
            call(
                ui,
                &wheel,
                "setDescendantFocusability",
                "(I)V",
                &[0x60000.into()],
            )?;
            call(
                ui,
                &wheel,
                "setValue",
                "(I)V",
                &[(current.min(labels.len() - 1) as i32).into()],
            )?;
            call(ui, &wheel, "setTextColor", "(I)V", &[ui.state.fg.into()])?;
            let holder = ui.column()?;
            ui.gravity(&holder, 17)?;
            ui.add(&holder, &wheel, WRAP, WRAP)?;
            sheet.view(ui, &holder)?;
            let wheel = ui.env.new_global_ref(&wheel)?;
            let save = ui.s(commit);
            sheet.row(ui, Row::new(&save).primary(), move |ui| {
                let index = ui.env.call_method(&wheel, "getValue", "()I", &[])?.i()? as usize;
                pick(ui, index)
            })?;
            Ok(())
        })
    }

    /// Scrolls the open sheet until `below` pixels under a search field show,
    /// or the field reaches the top. A sheet that shows both stays in place.
    pub(crate) fn show_below(&mut self, field: &Obj, below: i32) -> Result {
        if field.is_null() {
            return Ok(());
        }
        let height = self.env.call_method(field, "getHeight", "()I", &[])?.i()?;
        let top = -self.dp(TOP);
        let area = self.env.new_object(
            "android/graphics/Rect",
            "(IIII)V",
            &[0.into(), top.into(), 1.into(), (height + below).into()],
        )?;
        let at_once = self.still()?;
        call(
            self,
            field,
            "requestRectangleOnScreen",
            "(Landroid/graphics/Rect;Z)Z",
            &[(&area).into(), at_once.into()],
        )
    }

    /// A page is drawn for one window width, and behind an open sheet it is
    /// drawn again only once the sheet closes. After a turn its old side
    /// margins would squeeze it to a few letters, so it keeps its old width.
    pub(crate) fn hold_page_width(&mut self) -> Result {
        const CONTENT: i32 = 0x0102_0002; // android.R.id.content
        const CENTER_HORIZONTAL: i32 = 1;
        if crate::widgets::Surface::for_page(self.state.page).is_some() {
            return Ok(());
        }
        let mut page = get(
            self,
            self.activity,
            "findViewById",
            "(I)Landroid/view/View;",
            &[CONTENT.into()],
        )?;
        // Android's content frame, the root that Ui::show adds, then the page.
        for _ in 0..2 {
            if page.is_null() {
                return Ok(());
            }
            page = get(
                self,
                &page,
                "getChildAt",
                "(I)Landroid/view/View;",
                &[0.into()],
            )?;
        }
        if page.is_null() {
            return Ok(());
        }
        let width = self.env.call_method(&page, "getWidth", "()I", &[])?.i()?;
        let params = get(
            self,
            &page,
            "getLayoutParams",
            "()Landroid/view/ViewGroup$LayoutParams;",
            &[],
        )?;
        // A second turn keeps the width the page was drawn for.
        if width <= 0 || self.env.get_field(&params, "width", "I")?.i()? != MATCH {
            return Ok(());
        }
        self.env.set_field(&params, "width", "I", width.into())?;
        self.env
            .set_field(&params, "gravity", "I", CENTER_HORIZONTAL.into())?;
        call(
            self,
            &page,
            "setLayoutParams",
            "(Landroid/view/ViewGroup$LayoutParams;)V",
            &[(&params).into()],
        )
    }

    /// Whether a check box or radio row is on.
    pub(crate) fn is_checked(&mut self, row: &Obj) -> Result<bool> {
        self.env.call_method(row, "isChecked", "()Z", &[])?.z()
    }
    pub(crate) fn set_checked(&mut self, row: &Obj, on: bool) -> Result {
        call(self, row, "setChecked", "(Z)V", &[on.into()])?;
        if self.env.is_instance_of(row, "android/widget/CheckBox")? {
            speak_state(self, row, on)?;
        }
        Ok(())
    }
    /// Text that TalkBack calls a button, without the platform's button look.
    pub(crate) fn button(&mut self, text: &str, sp: f32) -> Result<Obj<'j>> {
        let view = widget(self, "android/widget/Button", text, sp)?;
        self.touchable(&view)?;
        Ok(view)
    }
    /// The app's touch feedback for any tappable view: a ripple, or an outline on e-ink.
    pub(crate) fn touchable(&mut self, view: &Obj) -> Result {
        let effect = feedback(self, None)?;
        set_drawable(self, view, "setBackground", &effect)
    }

    /// `fill` gives the sheet the whole height, for a list that scrolls inside it.
    pub(crate) fn raise(
        &mut self,
        fill: bool,
        build: impl FnOnce(&mut Self, &mut Sheet<'j>) -> Result,
    ) -> Result {
        let mut sheet = Sheet::new(self)?;
        build(self, &mut sheet)?;

        let scroll = sheet.scroll_view(self, fill)?;
        let root = self.view("android/widget/FrameLayout")?;
        self.set_id(&root, ROOT)?;
        let params = self.env.new_object(
            "android/widget/FrameLayout$LayoutParams",
            "(III)V",
            &[
                MATCH.into(),
                if fill { MATCH } else { WRAP }.into(),
                81.into(),
            ],
        )?;
        add_with(self, &root, &scroll, &params)?;
        self.on_click(&root, |ui| ui.dismiss())?;
        // The dimmed area closes the sheet on a tap. It is not a control of its own.
        call(self, &root, "setFocusable", "(Z)V", &[false.into()])?;
        call(
            self,
            &root,
            "setSoundEffectsEnabled",
            "(Z)V",
            &[false.into()],
        )?;
        unspoken(self, &root)?;
        let listener = self.listener(0)?;
        call(
            self,
            &root,
            "setOnApplyWindowInsetsListener",
            "(Landroid/view/View$OnApplyWindowInsetsListener;)V",
            &[(&listener).into()],
        )?;

        let style = resource(self, "SheetWindow", "style")?;
        let dialog = self.env.new_object(
            "android/app/Dialog",
            "(Landroid/content/Context;I)V",
            &[self.activity.into(), style.into()],
        )?;
        call(
            self,
            &dialog,
            "setContentView",
            "(Landroid/view/View;)V",
            &[(&root).into()],
        )?;
        let still = self.still()?;
        self.prepare_window(&dialog, fill, still)?;
        if let Some(action) = sheet.on_dismiss {
            self.after_dismiss(move |ui| action(ui))?;
        }
        // The window moves as a whole. All actions are visible together.
        self.present(&dialog)
    }

    fn prepare_window(&mut self, dialog: &Obj, fill: bool, still: bool) -> Result {
        let window = get(self, dialog, "getWindow", "()Landroid/view/Window;", &[])?;
        if still {
            call(self, &window, "setWindowAnimations", "(I)V", &[0.into()])?;
        }
        // ADJUST_RESIZE, and for pickers STATE_ALWAYS_HIDDEN: the picker decides about the keyboard.
        let mode = if fill { 0x13 } else { 0x10 }.into();
        call(self, &window, "setSoftInputMode", "(I)V", &[mode])?;
        let dark = self.state.dark;
        // Otherwise Android shows the bar for this window and the page behind
        // it moves down.
        let hide = !self.boolean("STATUS_BAR", false);
        if self.state.sdk >= 30 {
            call(
                self,
                &window,
                "setDecorFitsSystemWindows",
                "(Z)V",
                &[false.into()],
            )?;
            let bars = get(
                self,
                &window,
                "getInsetsController",
                "()Landroid/view/WindowInsetsController;",
                &[],
            )?;
            if !bars.is_null() {
                let light = if dark { 0 } else { 0x10 }.into();
                call(
                    self,
                    &bars,
                    "setSystemBarsAppearance",
                    "(II)V",
                    &[light, 0x10.into()],
                )?;
                if hide {
                    call(self, &bars, "hide", "(I)V", &[1.into()])?;
                    call(self, &bars, "setSystemBarsBehavior", "(I)V", &[2.into()])?;
                }
            }
        } else {
            let decor = get(self, &window, "getDecorView", "()Landroid/view/View;", &[])?;
            let flags = 0x700 | if hide { 0x1004 } else { 0 } | if dark { 0 } else { 0x10 };
            call(
                self,
                &decor,
                "setSystemUiVisibility",
                "(I)V",
                &[flags.into()],
            )?;
        }
        Ok(())
    }

    /// Android's time dialog over whatever is open. Cancelling calls nothing.
    pub(crate) fn pick_time(
        &mut self,
        title: &str,
        minute_of_day: i32,
        is_24h: bool,
        done: impl Fn(&mut Ui, i32) -> Result + 'static,
    ) -> Result {
        self.child_modal(|ui| {
            let style = match (ui.state.eink, ui.state.dark) {
                (false, true) => "TimeDialogDark",
                (false, false) => "TimeDialogLight",
                (true, true) => "TimeDialogInkDark",
                (true, false) => "TimeDialogInkLight",
            };
            let style = resource(ui, style, "style")?;
            let builder = ui.env.new_object(
                "android/app/AlertDialog$Builder",
                "(Landroid/content/Context;I)V",
                &[ui.activity.into(), style.into()],
            )?;
            let context = get(
                ui,
                &builder,
                "getContext",
                "()Landroid/content/Context;",
                &[],
            )?;
            let picker = ui.env.new_object(
                "android/widget/TimePicker",
                "(Landroid/content/Context;)V",
                &[(&context).into()],
            )?;
            ui.set_id(&picker, TIME)?;
            // The picker starts with a filled header, right under the title.
            ui.pad(&picker, 0, 12, 0, 0)?;
            let boxed = ui
                .env
                .call_static_method(
                    "java/lang/Boolean",
                    "valueOf",
                    "(Z)Ljava/lang/Boolean;",
                    &[is_24h.into()],
                )?
                .l()?;
            call(
                ui,
                &picker,
                "setIs24HourView",
                "(Ljava/lang/Boolean;)V",
                &[(&boxed).into()],
            )?;
            let minute = minute_of_day.rem_euclid(24 * 60);
            call(ui, &picker, "setHour", "(I)V", &[(minute / 60).into()])?;
            call(ui, &picker, "setMinute", "(I)V", &[(minute % 60).into()])?;

            const BUILDER: &str = "Landroid/app/AlertDialog$Builder;";
            let title = ui.js(title)?;
            call(
                ui,
                &builder,
                "setTitle",
                &format!("(Ljava/lang/CharSequence;){BUILDER}"),
                &[(&title).into()],
            )?;
            call(
                ui,
                &builder,
                "setView",
                &format!("(Landroid/view/View;){BUILDER}"),
                &[(&picker).into()],
            )?;
            for (button, text) in [
                ("setPositiveButton", 0x0104_000a),
                ("setNegativeButton", 0x0104_0000),
            ] {
                call(
                    ui,
                    &builder,
                    button,
                    &format!("(ILandroid/content/DialogInterface$OnClickListener;){BUILDER}"),
                    &[text.into(), (&Obj::null()).into()],
                )?;
            }
            let dialog = get(ui, &builder, "create", "()Landroid/app/AlertDialog;", &[])?;
            ui.present(&dialog)?;
            if ui.still()? {
                let window = get(ui, &dialog, "getWindow", "()Landroid/view/Window;", &[])?;
                call(ui, &window, "setWindowAnimations", "(I)V", &[0.into()])?;
            }
            // The button exists once the dialog is shown. A view listener replaces the
            // dialog's own, which would close it on an invalid typed time.
            let ok = get(
                ui,
                &dialog,
                "getButton",
                "(I)Landroid/widget/Button;",
                &[(-1).into()],
            )?;
            ui.on_click(&ok, move |ui| {
                let picker = ui.find(TIME)?;
                if picker.is_null()
                    || !ui
                        .env
                        .call_method(&picker, "validateInput", "()Z", &[])?
                        .z()?
                {
                    return Ok(());
                }
                call(ui, &picker, "clearFocus", "()V", &[])?;
                let hour = ui.env.call_method(&picker, "getHour", "()I", &[])?.i()?;
                let minute = ui.env.call_method(&picker, "getMinute", "()I", &[])?.i()?;
                ui.dismiss()?;
                done(ui, hour * 60 + minute)
            })
        })
    }
}

/// Whether the keyboard is for a field in this sheet. The one of the page
/// behind is closing, and lifting for it would open the sheet in mid-air.
fn typing(env: &mut JNIEnv, root: &Obj) -> Result<bool> {
    let field = env
        .call_method(root, "findFocus", "()Landroid/view/View;", &[])?
        .l()?;
    Ok(!field.is_null()
        && env
            .call_method(&field, "onCheckIsTextEditor", "()Z", &[])?
            .z()?)
}

/// The surface runs on under the navigation bar, so only its content moves up.
/// The keyboard instead lifts the whole sheet. Also runs after a rotation.
pub(crate) fn insets(env: &mut JNIEnv, root: &Obj, insets: &Obj) -> Result {
    let sdk = env
        .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
        .i()?;
    let (left, top, right, navigation, keyboard);
    if sdk >= 30 {
        let mut edges = |kinds: i32| {
            env.call_method(
                insets,
                "getInsets",
                "(I)Landroid/graphics/Insets;",
                &[kinds.into()],
            )?
            .l()
        };
        // System bars and cutout, then navigation bars, then the keyboard.
        let system = edges(0x87)?;
        let bars = edges(0x02)?;
        let ime = edges(0x08)?;
        left = env.get_field(&system, "left", "I")?.i()?;
        top = env.get_field(&system, "top", "I")?.i()?;
        right = env.get_field(&system, "right", "I")?.i()?;
        navigation = env.get_field(&bars, "bottom", "I")?.i()?;
        keyboard = env.get_field(&ime, "bottom", "I")?.i()?;
    } else {
        // Android 10 clears the stable insets before they reach this view, and
        // without them the navigation bar would count as a keyboard.
        let window = env
            .call_method(
                root,
                "getRootWindowInsets",
                "()Landroid/view/WindowInsets;",
                &[],
            )?
            .l()?;
        navigation = if window.is_null() {
            0
        } else {
            env.call_method(&window, "getStableInsetBottom", "()I", &[])?
                .i()?
        };
        let mut edge = |name: &str| env.call_method(insets, name, "()I", &[])?.i();
        left = edge("getSystemWindowInsetLeft")?;
        top = edge("getSystemWindowInsetTop")?;
        right = edge("getSystemWindowInsetRight")?;
        let bottom = edge("getSystemWindowInsetBottom")?;
        keyboard = if bottom > navigation { bottom } else { 0 };
    }
    let keyboard = if typing(env, root)? { keyboard } else { 0 };
    let edges = [left, top, right, keyboard].map(JValue::Int);
    env.call_method(root, "setPadding", "(IIII)V", &edges)?;

    let res = env
        .call_method(
            root,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let metrics = env
        .call_method(
            &res,
            "getDisplayMetrics",
            "()Landroid/util/DisplayMetrics;",
            &[],
        )?
        .l()?;
    let density = env.get_field(&metrics, "density", "F")?.f()?;
    let dp = |value: i32| (value as f32 * density).round() as i32;
    let scroll = env
        .call_method(
            root,
            "findViewById",
            "(I)Landroid/view/View;",
            &[SCROLL.into()],
        )?
        .l()?;
    if !scroll.is_null() {
        // Put both insets on the viewport so a row can never scroll
        // over the rounded corners or behind the navigation buttons.
        let bottom = if keyboard > 0 { 0 } else { navigation };
        let padding = [0, dp(TOP), 0, bottom].map(JValue::Int);
        env.call_method(&scroll, "setPadding", "(IIII)V", &padding)?;
        let wide = configuration(env, root, "screenWidthDp")? > 640;
        let params = env
            .call_method(
                &scroll,
                "getLayoutParams",
                "()Landroid/view/ViewGroup$LayoutParams;",
                &[],
            )?
            .l()?;
        // IME and system-bar insets can change on every frame. Reapplying
        // identical layout params would request a layout every time.
        let width = if wide { dp(640) } else { MATCH };
        if env.get_field(&params, "width", "I")?.i()? != width {
            env.set_field(&params, "width", "I", width.into())?;
            env.call_method(
                &scroll,
                "setLayoutParams",
                "(Landroid/view/ViewGroup$LayoutParams;)V",
                &[(&params).into()],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_choices_keep_their_original_state_while_live_choices_can_change() {
        for on in [false, true] {
            let radio = Row::new("8").choice(on).keep_open();
            assert_eq!(radio.check_to_restore(), None);
            assert_eq!(radio.dimmed().check_to_restore(), Some(on));
            assert_eq!(Row::new("8").choice(on).check_to_restore(), Some(on));
            assert_eq!(Row::new("Flag").checked(on).check_to_restore(), Some(on));
            assert_eq!(
                Row::new("Flag").checked(on).keep_open().check_to_restore(),
                None
            );
        }
    }

    #[test]
    fn a_row_speaks_its_summary_with_its_label() {
        assert_eq!(Row::new("Theme").description(), "Theme");
        assert_eq!(
            Row::new("Theme").summary("Dark").description(),
            "Theme, Dark"
        );
    }
}
