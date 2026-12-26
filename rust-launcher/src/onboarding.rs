//! Both setup steps are optional. No default role or system permission is
//! requested until the user selects its row.
use crate::{MATCH, Obj, Page, Result, Ui, WRAP, now_ms, saved, sheet::align_start};
use std::cell::Cell;

const VERSION: i32 = 3;
const KEY: &str = "ONBOARDING_VERSION_SEEN";
const GUIDE_TOPICS: i32 = 6220;
const SCROLL: i32 = 6221;
const GUIDES: [&str; 8] = [
    "home",
    "search",
    "tools",
    "gestures",
    "calm",
    "quiet",
    "appearance",
    "data",
];

#[derive(Default)]
pub(crate) struct State {
    calm: bool,
    configuring: bool,
    guide: bool,
    requested: Option<i64>,
    /// Where the next redraw starts. None keeps the reader's place.
    scroll: Option<i32>,
}
const SETUP_STATE: &str = "com.parem.launcher.setup";
const SETUP_SCROLL: &str = "com.parem.launcher.setup_scroll";

impl State {
    fn guide_label(&self) -> &'static str {
        if self.guide {
            "onboarding_guide_expanded"
        } else {
            "onboarding_guide_collapsed"
        }
    }

    fn flags(&self) -> i32 {
        i32::from(self.calm)
            | i32::from(self.guide) << 1
            | i32::from(self.requested.is_some()) << 2
            | i32::from(self.configuring) << 3
    }

    fn from_flags(flags: i32, default_home: bool) -> Self {
        Self {
            configuring: flags & 8 != 0,
            calm: default_home || flags & 1 != 0,
            guide: flags & 2 != 0,
            // A recreated activity can retry immediately without opening
            // the role dialog as though this were the user's first request.
            requested: (flags & 4 != 0).then_some(0),
            scroll: None,
        }
    }
}

pub fn save(ui: &mut Ui, bundle: &Obj) -> Result {
    if ui.state.page == Page::Onboarding {
        let flags = ui.state.onboarding.flags();
        saved::put_int(ui, bundle, SETUP_STATE, flags)?;
        let y = scroll_position(ui)?;
        saved::put_int(ui, bundle, SETUP_SCROLL, y)?;
    }
    Ok(())
}

fn scroll_position(ui: &mut Ui) -> Result<i32> {
    let scroll = ui.find(SCROLL)?;
    if scroll.is_null() {
        return Ok(0);
    }
    ui.env.call_method(&scroll, "getScrollY", "()I", &[])?.i()
}

pub fn initialize(ui: &mut Ui, saved: &Obj) -> Result {
    if ui.int(KEY, 0) < VERSION && ui.can_be_home() {
        ui.state.page = Page::Onboarding;
        let (flags, y) = if saved.is_null() {
            (0, 0)
        } else {
            (
                saved::get_int(ui, saved, SETUP_STATE)?,
                saved::get_int(ui, saved, SETUP_SCROLL)?,
            )
        };
        ui.state.onboarding = State::from_flags(flags, ui.is_default_home());
        ui.state.onboarding.scroll = Some(y);
    }
    Ok(())
}
pub fn resume(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Onboarding || !ui.state.dialogs.is_empty() {
        return Ok(());
    }
    if !ui.state.onboarding.calm && ui.is_default_home() {
        return next(ui);
    }
    if ui.state.onboarding.calm && ui.state.initialized {
        refresh_rows(ui)?;
    }
    Ok(())
}
fn next(ui: &mut Ui) -> Result {
    ui.state.onboarding.calm = true;
    show_step(ui)
}
/// Another step starts at its top.
fn show_step(ui: &mut Ui) -> Result {
    ui.state.onboarding.scroll = Some(0);
    ui.refresh()
}
pub fn back(ui: &mut Ui) -> Result {
    if ui.state.onboarding.configuring {
        ui.state.onboarding.configuring = false;
        show_step(ui)
    } else if ui.state.onboarding.guide {
        Step::Guide.open(ui)
    } else if ui.state.onboarding.calm {
        finish(ui)
    } else {
        next(ui)
    }
}
fn finish(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Onboarding {
        return Ok(());
    }
    ui.set_int(KEY, VERSION)?;
    let previous = ui.state.stack.pop().unwrap_or(Page::Home);
    ui.enter(previous)
}
fn request_home(ui: &mut Ui) -> Result {
    let now = now_ms();
    if let Some(last) = ui.state.onboarding.requested
        && (0..1000).contains(&(now - last))
    {
        return Ok(());
    }
    ui.state.onboarding.requested = Some(now);
    // It counts refusals, and opens Android's Home settings once the prompt is spent.
    ui.set_default_home()
}

fn label<'j>(ui: &mut Ui<'_, 'j>, parent: &Obj, key: &str, sp: f32, top: i32) -> Result<Obj<'j>> {
    let value = ui.s(key);
    let text = if sp >= 24.0 {
        ui.title(&value, sp)?
    } else {
        ui.text(&value, sp)?
    };
    if sp >= 24.0 {
        ui.env
            .call_method(&text, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
    }
    if sp < 16.0 {
        ui.color(&text, ui.state.muted)?;
    }
    align_start(ui, &text)?;
    ui.pad(&text, 0, top, 0, 0)?;
    ui.add(parent, &text, MATCH, WRAP)?;
    Ok(text)
}
fn button(
    ui: &mut Ui,
    parent: &Obj,
    key: &str,
    primary: bool,
    action: impl Fn(&mut Ui) -> Result + 'static,
) -> Result {
    let value = ui.s(key);
    let view = ui.button(&value, 18.0)?;
    align_start(ui, &view)?;
    ui.pad(&view, 0, 14, 0, 14)?;
    ui.color(
        &view,
        if primary {
            ui.state.accent
        } else {
            ui.state.muted
        },
    )?;
    ui.on_click(&view, action)?;
    ui.add(parent, &view, MATCH, WRAP)
}
// The optional actions can change while a system screen or nested
// sheet is open. Keep the same rows, focus and scroll position on return.
#[derive(Clone, Copy)]
enum Step {
    Usage,
    Quiet,
    Grayscale,
    Guide,
}

const STEPS: [Step; 3] = [Step::Usage, Step::Quiet, Step::Grayscale];
impl Step {
    /// The row, then its status and its caption.
    fn id(self) -> i32 {
        6200 + 3 * self as i32
    }

    fn labels(self, ui: &mut Ui) -> (&'static str, &'static str) {
        match self {
            Self::Usage => ("screen_time", "onboarding_screen_time_caption"),
            Self::Quiet => ("onboarding_row_quiet", "onboarding_row_quiet_caption"),
            // The caption describes a setup that is then done.
            Self::Grayscale if ui.grayscale_granted() => ("grayscale", ""),
            Self::Grayscale => ("grayscale", "onboarding_row_grayscale_caption"),
            Self::Guide => ("onboarding_feature_guide", ""),
        }
    }

    fn status(self, ui: &mut Ui) -> &'static str {
        match self {
            Self::Usage if ui.usage_granted() => "on",
            Self::Quiet if ui.quiet_enabled() => {
                if ui.quiet_access() {
                    "on"
                } else {
                    "quiet_needs_access"
                }
            }
            Self::Grayscale if ui.grayscale_granted() => {
                if ui.boolean("GRAYSCALE_MANUAL", false) {
                    "on"
                } else if ui.boolean("GRAYSCALE_ON_FOCUS", false)
                    || ui.boolean("GRAYSCALE_ON_LIMIT", false)
                {
                    "grayscale_automatic"
                } else {
                    "off"
                }
            }
            Self::Guide => ui.state.onboarding.guide_label(),
            _ => "onboarding_set_up",
        }
    }

    fn open(self, ui: &mut Ui) -> Result {
        match self {
            Self::Usage => ui.screen_time(),
            Self::Quiet => ui.quiet_settings(),
            Self::Grayscale => ui.grayscale_settings(),
            Self::Guide => {
                let topics = ui.find(GUIDE_TOPICS)?;
                if topics.is_null() {
                    return Ok(());
                }
                let expanded = !ui.state.onboarding.guide;
                show_guide(ui, &topics, expanded)?;
                ui.state.onboarding.guide = expanded;
                self.refresh(ui)
            }
        }
    }

    fn add(self, ui: &mut Ui, parent: &Obj) -> Result {
        let (key, subtitle) = self.labels(ui);
        let status = self.status(ui);
        setup_row(ui, parent, key, subtitle, status, Some(self), move |ui| {
            self.open(ui)
        })
    }

    fn refresh(self, ui: &mut Ui) -> Result {
        let row = ui.find(self.id())?;
        let status = ui.find(self.id() + 1)?;
        if row.is_null() || status.is_null() {
            return Ok(());
        }
        let (key, subtitle) = self.labels(ui);
        let value = self.status(ui);
        let state = ui.s(value);
        ui.set_text(&status, &state)?;
        let caption = ui.find(self.id() + 2)?;
        if subtitle.is_empty() && !caption.is_null() {
            ui.env
                .call_method(&caption, "setVisibility", "(I)V", &[8.into()])?;
        }
        describe_status(ui, &row, key, subtitle, &state)
    }
}

pub(crate) fn refresh_rows(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Onboarding || !ui.state.onboarding.calm {
        return Ok(());
    }
    for step in STEPS {
        step.refresh(ui)?;
    }
    Ok(())
}

/// Beside its status, a title in large text breaks inside a word on a narrow
/// screen. The status then goes below it.
fn stacked(width: f32, scale: f32) -> bool {
    width - 64. < 220. * scale
}

fn setup_row(
    ui: &mut Ui,
    parent: &Obj,
    key: &str,
    subtitle: &str,
    status: &str,
    step: Option<Step>,
    action: impl Fn(&mut Ui) -> Result + 'static,
) -> Result {
    let state = ui.s(status);
    let below = stacked(
        ui.state.width as f32 / ui.state.density,
        ui.state.system_scale * ui.state.scale,
    );
    let row = if below { ui.column()? } else { ui.row()? };
    ui.gravity(&row, 16)?;
    ui.pad(&row, 0, 12, 0, 12)?;
    let group = ui.column()?;
    label(ui, &group, key, 18.0, 0)?;
    if !subtitle.is_empty() {
        let caption = label(ui, &group, subtitle, 14.0, 2)?;
        if let Some(step) = step {
            ui.set_id(&caption, step.id() + 2)?;
        }
    }
    let status = ui.text(&state, 15.0)?;
    ui.color(&status, ui.state.accent)?;
    if below {
        ui.add(&row, &group, MATCH, WRAP)?;
        ui.pad(&status, 0, 4, 0, 0)?;
    } else {
        ui.weight(&row, &group, 0, WRAP, 1.0)?;
        ui.pad(&status, 12, 0, 0, 0)?;
    }
    ui.add(&row, &status, WRAP, WRAP)?;
    if let Some(step) = step {
        ui.set_id(&row, step.id())?;
        ui.set_id(&status, step.id() + 1)?;
    }
    describe_status(ui, &row, key, subtitle, &state)?;
    ui.on_click(&row, action)?;
    ui.add(parent, &row, MATCH, WRAP)
}
fn describe_status(ui: &mut Ui, row: &Obj, key: &str, subtitle: &str, state: &str) -> Result {
    let mut speech = ui.s(key);
    if !subtitle.is_empty() {
        speech.push_str(". ");
        speech.push_str(&ui.s(subtitle));
    }
    if ui.state.sdk >= 30 {
        let text = ui.js(state)?;
        ui.env.call_method(
            row,
            "setStateDescription",
            "(Ljava/lang/CharSequence;)V",
            &[(&text).into()],
        )?;
    } else {
        speech.push_str(". ");
        speech.push_str(state);
    }
    ui.describe(row, &speech)
}
fn gap(ui: &mut Ui, parent: &Obj) -> Result {
    let gap = ui.view("android/view/View")?;
    ui.add(parent, &gap, MATCH, ui.dp(32))
}
fn calm(ui: &mut Ui, parent: &Obj) -> Result {
    label(ui, parent, "onboarding_calm_title", 28.0, 0)?;
    label(ui, parent, "onboarding_calm_body", 18.0, 16)?;
    gap(ui, parent)?;
    if ui.state.onboarding.configuring {
        for step in STEPS {
            step.add(ui, parent)?;
        }
        // Home stays on this page during setup, so it needs its own way out.
        return button(ui, parent, "onboarding_done", true, finish);
    }
    button(ui, parent, "onboarding_done", true, finish)?;
    button(ui, parent, "menu_setup_calm", false, |ui| {
        ui.state.onboarding.configuring = true;
        show_step(ui)
    })?;
    Step::Guide.add(ui, parent)?;
    let topics = ui.column()?;
    ui.set_id(&topics, GUIDE_TOPICS)?;
    show_guide(ui, &topics, ui.state.onboarding.guide)?;
    ui.add(parent, &topics, MATCH, WRAP)
}

/// Build the topics on first expansion (including a restored open guide).
/// The same scroll view, toggle and actions survive subsequent toggles.
fn show_guide(ui: &mut Ui, topics: &Obj, expanded: bool) -> Result {
    if expanded {
        let built = ui
            .env
            .call_method(topics, "getChildCount", "()I", &[])?
            .i()? as usize;
        for key in GUIDES.into_iter().skip(built / 2) {
            label(ui, topics, &format!("onboarding_guide_{key}"), 24., 24)?;
            label(ui, topics, &format!("onboarding_guide_{key}_body"), 18., 8)?;
        }
    }
    ui.env
        .call_method(
            topics,
            "setVisibility",
            "(I)V",
            &[if expanded { 0 } else { 8 }.into()],
        )?
        .v()
}

pub fn render(ui: &mut Ui) -> Result {
    // A rotation or a new theme redraws the page someone is reading.
    let y = match ui.state.onboarding.scroll.take() {
        Some(y) => y,
        None => scroll_position(ui)?,
    };
    let body = ui.column()?;
    let width = (ui.state.width as f32 / ui.state.density) as i32;
    let side = 32.max((width - 560) / 2);
    let short = ui.state.height < ui.dp(630);
    ui.pad(&body, side, if short { 32 } else { 76 }, side, 32)?;
    if ui.state.onboarding.calm {
        calm(ui, &body)?;
    } else {
        label(ui, &body, "onboarding_home_screen_title", 28.0, 0)?;
        label(ui, &body, "onboarding_home_screen_body", 18.0, 16)?;
        label(ui, &body, "onboarding_home_screen_reassure", 14.0, 8)?;
        gap(ui, &body)?;
        button(ui, &body, "onboarding_set_home", true, request_home)?;
        button(ui, &body, "not_now", false, next)?;
    }
    let scroll = ui.scroll(&body)?;
    ui.set_id(&scroll, SCROLL)?;
    if y > 0 {
        let pending = Cell::new(true);
        ui.on_layout(&scroll, move |ui| {
            if pending.replace(false) {
                let scroll = ui.find(SCROLL)?;
                ui.env
                    .call_method(&scroll, "scrollTo", "(II)V", &[0.into(), y.into()])?;
            }
            Ok(())
        })?;
    }
    ui.show(&scroll)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_label_tracks_expansion_and_restoration_independently_of_setup_actions() {
        let mut state = State::from_flags(5, false);
        for (expanded, label) in [
            (true, "onboarding_guide_expanded"),
            (false, "onboarding_guide_collapsed"),
            (true, "onboarding_guide_expanded"),
        ] {
            state.guide = !state.guide;
            assert_eq!(state.guide, expanded);
            assert_eq!(state.guide_label(), label);
            state = State::from_flags(state.flags(), false);
            assert_eq!(state.guide_label(), label);
            assert!(state.calm && state.requested.is_some());
        }
    }

    #[test]
    fn a_status_moves_below_its_title_only_in_large_text() {
        for (width, scale) in [(360., 1.), (360., 1.15), (411., 1.5), (800., 2.)] {
            assert!(!stacked(width, scale), "{width} {scale}");
        }
        for (width, scale) in [(360., 2.), (360., 1.5), (411., 2.)] {
            assert!(stacked(width, scale), "{width} {scale}");
        }
    }

    #[test]
    fn recreation_keeps_setup_and_retries_and_respects_new_home_role() {
        for flags in 0..16 {
            assert_eq!(State::from_flags(flags, false).flags(), flags);
            assert_eq!(State::from_flags(flags, true).flags(), flags | 1);
        }
    }
}
